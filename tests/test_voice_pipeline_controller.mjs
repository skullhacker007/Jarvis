import assert from "node:assert/strict";
import {
  VoicePipelineController,
  VOICE_STATES,
  float32ToPcm16,
  isDuplicateTranscript,
} from "../src/modules/voicePipeline.js";

// Lightweight mock browser environment for Node.js verification
function installMockBrowserEnv() {
  let trackStoppedCount = 0;
  let activeAudioSources = 0;
  let maxConcurrentAudioSources = 0;
  let audioStartCalls = 0;
  let audioStopCalls = 0;
  let wsInstances = [];
  let getUserMediaCalls = 0;

  globalThis.window = {
    addEventListener: () => {},
    AudioContext: class MockAudioContext {
      constructor() {
        this.state = "running";
        this.sampleRate = 16000;
        this.destination = {};
      }
      async resume() { this.state = "running"; }
      async close() { this.state = "closed"; }
      async decodeAudioData(buf) { return { duration: 0.2, byteLength: buf.byteLength }; }
      createGain() { return { gain: { value: 1 }, connect: () => {} }; }
      createMediaStreamSource() { return { connect: () => {}, disconnect: () => {} }; }
      createScriptProcessor() {
        return { onaudioprocess: null, connect: () => {}, disconnect: () => {} };
      }
      createBufferSource() {
        const src = {
          buffer: null,
          onended: null,
          connect: () => {},
          disconnect: () => {},
          start: () => {
            audioStartCalls += 1;
            activeAudioSources += 1;
            maxConcurrentAudioSources = Math.max(maxConcurrentAudioSources, activeAudioSources);
            src._timer = setTimeout(() => {
              activeAudioSources = Math.max(0, activeAudioSources - 1);
              if (typeof src.onended === "function") src.onended();
            }, 35);
          },
          stop: () => {
            audioStopCalls += 1;
            if (src._timer) clearTimeout(src._timer);
            activeAudioSources = Math.max(0, activeAudioSources - 1);
            if (typeof src.onended === "function") src.onended();
          },
        };
        return src;
      }
    },
    speechSynthesis: {
      cancel: () => {},
    },
  };

  Object.defineProperty(globalThis, "navigator", {
    configurable: true,
    value: {
      mediaDevices: {
        getUserMedia: async () => {
          getUserMediaCalls += 1;
          return {
            getTracks: () => [{ stop: () => { trackStoppedCount += 1; } }],
          };
        },
      },
    },
  });

  globalThis.WebSocket = class MockWebSocket {
    static OPEN = 1;
    constructor(url) {
      this.url = url;
      this.readyState = 1;
      this.sent = [];
      wsInstances.push(this);
      setTimeout(() => {
        if (typeof this.onopen === "function") this.onopen();
      }, 5);
    }
    send(data) { this.sent.push(data); }
    close() {
      this.readyState = 3;
      if (typeof this.onclose === "function") this.onclose();
    }
  };

  return {
    getStats: () => ({
      trackStoppedCount,
      activeAudioSources,
      maxConcurrentAudioSources,
      audioStartCalls,
      audioStopCalls,
      wsInstances,
      getUserMediaCalls,
    }),
  };
}

async function runTests() {
  const env = installMockBrowserEnv();

  // Helper: mock Cartesia TTS fetch with configurable delay
  let ttsDelayMs = 10;
  let ttsAbortedCount = 0;
  globalThis.fetch = async (_url, opts = {}) => {
    return new Promise((resolve, reject) => {
      if (opts.signal?.aborted) {
        ttsAbortedCount += 1;
        return reject(Object.assign(new Error("Aborted"), { name: "AbortError" }));
      }
      const timer = setTimeout(() => {
        resolve({
          ok: true,
          arrayBuffer: async () => new Uint8Array([1, 2, 3, 4]).buffer,
        });
      }, ttsDelayMs);
      opts.signal?.addEventListener("abort", () => {
        clearTimeout(timer);
        ttsAbortedCount += 1;
        reject(Object.assign(new Error("Aborted"), { name: "AbortError" }));
      });
    });
  };

  // 1. PCM16 conversion & duplicate transcript detection
  const pcm = float32ToPcm16(new Float32Array([0, 0.5, -0.5, 1.0, -1.0]), 16000);
  assert.equal(pcm.length, 5);
  assert.equal(isDuplicateTranscript("What is the time", "what is the time?"), true);
  assert.equal(isDuplicateTranscript("Open notepad", "What is the weather"), false);

  const states = [];
  const finals = [];
  let interruptedCount = 0;
  const ctrl = new VoicePipelineController({
    onStateChange: (s) => states.push(s),
    onFinalTranscript: (t) => finals.push(t),
    onInterrupt: () => { interruptedCount += 1; },
  });

  // Scenario 1 & 3: Normal conversation + Long AI response (sentence-by-sentence, zero overlap)
  const req1 = ctrl.beginNewRequest();
  const s1 = ctrl.prefetchSentenceAudio("Hello sir.", req1);
  const s2 = ctrl.prefetchSentenceAudio("All systems are nominal.", req1);
  await ctrl.playPreparedAudio(await s1, req1);
  await ctrl.playPreparedAudio(await s2, req1);
  assert.equal(env.getStats().maxConcurrentAudioSources, 1, "Must never overlap audio");

  // Scenario 2 & 7: Rapid consecutive questions + Network delay during TTS
  ttsDelayMs = 80;
  const req2 = ctrl.beginNewRequest();
  const slowFetch = ctrl.prefetchSentenceAudio("Old slow response.", req2);
  const req3 = ctrl.beginNewRequest(); // Immediately supersede req2
  const slowResult = await slowFetch;
  assert.equal(slowResult, null, "Stale TTS request must be cancelled/ignored");
  assert.ok(ttsAbortedCount >= 1, "Pending TTS fetch must abort");
  await ctrl.playPreparedAudio({ audioBuffer: { duration: 0.1 } }, req2);
  assert.equal(ctrl.isRequestActive(req2), false, "Stale requestId must remain invalid");
  assert.equal(ctrl.isRequestActive(req3), true);

  // Scenario 4: Strict "stop"/"wait" barge-in (noise SpeechStarted, other speech, echo, and non-start "wait" must NOT interrupt)
  ttsDelayMs = 5;
  const req4 = ctrl.beginNewRequest();
  const prep4 = await ctrl.prefetchSentenceAudio("Please wait a moment while I check that.", req4);
  const playPromise4 = ctrl.playPreparedAudio(prep4, req4);
  await new Promise((r) => setTimeout(r, 10));

  // 4a. Noise-only SpeechStarted during playback must NOT interrupt
  ctrl._handleDeepgramMessage(JSON.stringify({ type: "SpeechStarted" }));
  assert.equal(interruptedCount, 0, "Noise SpeechStarted must NOT interrupt");

  // 4b. Other speech during playback must NOT interrupt
  ctrl._handleDeepgramMessage(JSON.stringify({
    type: "Results",
    is_final: true,
    channel: { alternatives: [{ transcript: "maybe check the weather later" }] },
  }));
  assert.equal(interruptedCount, 0, "Non-keyword speech must NOT interrupt");

  // 4c. "I can't wait to hear" must NOT interrupt (not start-anchored)
  ctrl._handleDeepgramMessage(JSON.stringify({
    type: "Results",
    is_final: false,
    channel: { alternatives: [{ transcript: "I can't wait to hear" }] },
  }));
  assert.equal(interruptedCount, 0, "Mid-sentence 'wait' must NOT interrupt");

  // 4d. JARVIS's own "wait" in its speech is filtered as echo and must NOT interrupt
  ctrl._handleDeepgramMessage(JSON.stringify({
    type: "Results",
    is_final: false,
    channel: { alternatives: [{ transcript: "wait" }] },
  }));
  assert.equal(interruptedCount, 0, "JARVIS's own echoed 'wait' must NOT interrupt");

  // 4e. Explicit interim "stop" at start of utterance DOES interrupt immediately
  ctrl._handleDeepgramMessage(JSON.stringify({
    type: "Results",
    is_final: false,
    channel: { alternatives: [{ transcript: "Stop." }] },
  }));
  await playPromise4;
  assert.equal(interruptedCount, 1, "Explicit interim 'Stop.' must trigger onInterrupt");
  assert.equal(ctrl.isRequestActive(req4), false, "Interrupted request must never resume");
  assert.ok(states.includes(VOICE_STATES.INTERRUPTED));

  // 4f. Idle "stop" does NOT trigger barge-in onInterrupt; it routes as a normal final transcript
  ctrl._handleDeepgramMessage(JSON.stringify({
    type: "Results",
    is_final: true,
    speech_final: true,
    channel: { alternatives: [{ transcript: "stop" }] },
  }));
  assert.equal(interruptedCount, 1, "Idle 'stop' must NOT trigger barge-in");
  assert.equal(finals[finals.length - 1], "stop");
  finals.length = 0;

  // 4g. After normal playback finishes (without barge-in), isPlaying resets to false and next command works
  const req4g = ctrl.beginNewRequest();
  const prep4g = await ctrl.prefetchSentenceAudio("Systems ready.", req4g);
  await ctrl.playPreparedAudio(prep4g, req4g);
  assert.equal(ctrl.isPlaying, false, "isPlaying must reset to false after normal playback completes");
  ctrl._handleDeepgramMessage(JSON.stringify({
    type: "Results",
    is_final: true,
    speech_final: true,
    channel: { alternatives: [{ transcript: "open notepad" }] },
  }));
  assert.equal(finals[finals.length - 1], "open notepad", "Speech after playback must be processed normally");
  finals.length = 0;

  // Scenario 5 & 6: Multiple microphone start/stop actions & repeated button clicks
  const startResults = await Promise.all([
    ctrl.startListening(),
    ctrl.startListening(),
    ctrl.startListening(),
  ]);
  assert.deepEqual(startResults, [true, true, true]);
  assert.equal(env.getStats().getUserMediaCalls, 1, "Repeated clicks must only open ONE mic session");
  assert.equal(ctrl.isListening(), true);

  // Duplicate STT transcript suppression
  ctrl._handleDeepgramMessage(JSON.stringify({
    type: "Results",
    is_final: true,
    speech_final: true,
    channel: { alternatives: [{ transcript: "Check system status" }] },
  }));
  ctrl._handleDeepgramMessage(JSON.stringify({
    type: "Results",
    is_final: true,
    speech_final: true,
    channel: { alternatives: [{ transcript: "check system status" }] },
  }));
  assert.equal(finals.length, 1, "Duplicate final transcripts must be suppressed");

  ctrl.stopListening();
  assert.equal(ctrl.isListening(), false);
  assert.equal(env.getStats().trackStoppedCount, 1);

  // Scenario 9: Mute/unmute during playback
  const req5 = ctrl.beginNewRequest();
  const prep5 = await ctrl.prefetchSentenceAudio("Testing mute during playback.", req5);
  const playPromise5 = ctrl.playPreparedAudio(prep5, req5);
  await new Promise((r) => setTimeout(r, 10));
  ctrl.setMuted(true);
  await playPromise5;
  assert.equal(ctrl.isPlaying, false, "Mute must immediately stop active playback");
  ctrl.setMuted(false);

  // Scenario 10: Anti-aliased 48kHz->16kHz downsampling & echo rejection + fallback speak
  const downsampled = float32ToPcm16(new Float32Array([0.3, 0.3, 0.3, -0.6, -0.6, -0.6]), 48000);
  assert.equal(downsampled.length, 2, "48kHz to 16kHz must downsample 3:1");
  assert.ok(downsampled[0] > 9000 && downsampled[1] < -18000, "Downsampled values must preserve averaged amplitude");

  const echoFinals = [];
  let fallbackSpoken = "";
  const ctrl2 = new VoicePipelineController({
    onFinalTranscript: (t) => echoFinals.push(t),
    onFallbackSpeak: async (text) => { fallbackSpoken = text; },
  });
  const reqEcho = ctrl2.beginNewRequest();
  await ctrl2.playPreparedAudio({ audioBuffer: { duration: 0.2 }, text: "All systems are nominal, sir." }, reqEcho);
  // Simulate speaker echo picked up right after playback
  ctrl2._handleDeepgramMessage(JSON.stringify({
    type: "Results",
    is_final: true,
    speech_final: true,
    channel: { alternatives: [{ transcript: "all systems are nominal" }] },
  }));
  assert.equal(echoFinals.length, 0, "Echo of JARVIS speech must be ignored");

  // Simulate TTS HTTP failure triggering onFallbackSpeak
  globalThis.fetch = async () => ({ ok: false, arrayBuffer: async () => new ArrayBuffer(0) });
  const reqFb = ctrl2.beginNewRequest();
  const prepFb = await ctrl2.prefetchSentenceAudio("Fallback voice check.", reqFb);
  assert.equal(prepFb?.fallbackText, "Fallback voice check.");
  await ctrl2.playPreparedAudio(prepFb, reqFb);
  assert.equal(fallbackSpoken, "Fallback voice check.");
  ctrl2.destroy();

  // Scenario 8: Browser refresh / component unmount cleanup
  await ctrl.startListening();
  ctrl.destroy();
  assert.equal(ctrl.isListening(), false);
  assert.equal(env.getStats().maxConcurrentAudioSources, 1, "Zero overlapping audio across all scenarios");

  console.log("All 10 VoicePipelineController scenarios passed!");
}

runTests().catch((err) => {
  console.error(err);
  process.exit(1);
});
