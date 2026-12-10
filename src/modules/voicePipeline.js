// =============================================================
// JARVIS UNIFIED VOICE PIPELINE CONTROLLER
// Microphone -> Deepgram STT -> Groq AI -> bm_george TTS -> Audio
// Enforces: single playback controller, single mic session,
// request-ID cancellation tokens, and instant barge-in.
// =============================================================

export const VOICE_STATES = Object.freeze({
  IDLE: "idle",
  LISTENING: "listening",
  PROCESSING: "processing",
  SPEAKING: "speaking",
  INTERRUPTED: "interrupted",
  ERROR: "error",
});

import { authFetch, withWsAuth } from "./tauriBridge.js";

const ROUTER_HTTP_BASE = "http://127.0.0.1:5008";
const ROUTER_WS_BASE = "ws://127.0.0.1:5008";
const LOCAL_TTS_URL = "http://127.0.0.1:5000/v1/audio/speech";
const TARGET_SAMPLE_RATE = 16000;

/**
 * Downsample Float32Array audio from inputSampleRate to 16 kHz Int16Array PCM.
 */
export function float32ToPcm16(float32Buffer, inputSampleRate = TARGET_SAMPLE_RATE) {
  if (!float32Buffer || float32Buffer.length === 0) {
    return new Int16Array(0);
  }
  if (inputSampleRate === TARGET_SAMPLE_RATE) {
    const out = new Int16Array(float32Buffer.length);
    for (let i = 0; i < float32Buffer.length; i++) {
      const s = Math.max(-1, Math.min(1, float32Buffer[i]));
      out[i] = s < 0 ? s * 0x8000 : s * 0x7fff;
    }
    return out;
  }

  const ratio = inputSampleRate / TARGET_SAMPLE_RATE;
  const outLength = Math.max(1, Math.floor(float32Buffer.length / ratio));
  const out = new Int16Array(outLength);
  for (let i = 0; i < outLength; i++) {
    const startIdx = Math.floor(i * ratio);
    const endIdx = Math.min(float32Buffer.length, Math.max(startIdx + 1, Math.floor((i + 1) * ratio)));
    let sum = 0;
    for (let j = startIdx; j < endIdx; j++) {
      sum += float32Buffer[j];
    }
    const avg = sum / (endIdx - startIdx);
    const s = Math.max(-1, Math.min(1, avg));
    out[i] = s < 0 ? s * 0x8000 : s * 0x7fff;
  }
  return out;
}

/**
 * Check if two consecutive transcripts are duplicates or near-duplicates.
 */
export function isDuplicateTranscript(textA, textB) {
  if (!textA || !textB) return false;
  const a = textA.toLowerCase().replace(/[^a-z0-9 ]/g, "").trim();
  const b = textB.toLowerCase().replace(/[^a-z0-9 ]/g, "").trim();
  if (!a || !b) return false;
  if (a === b) return true;
  if (a.includes(b) || b.includes(a)) {
    const minLen = Math.min(a.length, b.length);
    const maxLen = Math.max(a.length, b.length);
    if (maxLen > 0 && minLen / maxLen > 0.65) return true;
  }
  const wordsA = new Set(a.split(/\s+/).filter(Boolean));
  const wordsB = new Set(b.split(/\s+/).filter(Boolean));
  let intersection = 0;
  for (const w of wordsA) {
    if (wordsB.has(w)) intersection++;
  }
  const union = new Set([...wordsA, ...wordsB]).size;
  return union > 0 && intersection / union >= 0.75;
}

export class VoicePipelineController {
  constructor(options = {}) {
    this.onStateChange = options.onStateChange || (() => {});
    this.onInterimTranscript = options.onInterimTranscript || (() => {});
    this.onFinalTranscript = options.onFinalTranscript || (() => {});
    this.onInterrupt = options.onInterrupt || (() => {});
    this.onError = options.onError || (() => {});
    this.connectOutputNode = options.connectOutputNode || null;
    this.onFallbackSpeak = options.onFallbackSpeak || null;
    this.onMicReady = options.onMicReady || null;
    this.onPlaybackStart = options.onPlaybackStart || (() => {});
    this.onPlaybackEnd = options.onPlaybackEnd || (() => {});

    // Cancellation & single-playback state
    this.activeRequestId = 0;
    this.playbackCtx = null;
    this.currentSourceNode = null;
    this._currentPlaybackDone = null;
    this._lastPlaybackRequestId = 0;
    this._lastPlaybackEndedAt = 0;
    this._lastPlayedText = "";
    this._currentPlayingText = "";
    this._recentSpokenTexts = [];
    this.activeLlmController = null;
    this.activeTtsControllers = new Set();
    this.isPlaying = false;
    this.muted = false;
    this.interruptionEnabled = true;

    // Single microphone & Deepgram STT session state
    this.micStream = null;
    this.micCtx = null;
    this.micSource = null;
    this.micProcessor = null;
    this.sttWs = null;
    this.speechRecognition = null;
    this._sttDisabled = false;
    this.micState = "idle"; // "idle" | "starting" | "listening" | "stopping"
    this.micStartPromise = null;
    this.keepAliveTimer = null;
    this._lastAudioSentAt = 0;
    this._wsReconnectTimer = null;
    this._wsReconnectAttempts = 0;

    // Transcript deduplication & utterance accumulation
    this.utteranceBuffer = "";
    this.lastFinalText = "";
    this.lastFinalAt = 0;

    // Lifecycle cleanup
    this._destroyed = false;
    this._boundCleanup = () => this.destroy();
    if (typeof window !== "undefined") {
      window.addEventListener("beforeunload", this._boundCleanup, { once: true });
      window.addEventListener("pagehide", this._boundCleanup, { once: true });
    }
  }

  /**
   * Allocate and return a fresh request ID, cancelling any prior request.
   */
  beginNewRequest() {
    this.stopAllAudio("superseded");
    return this.activeRequestId;
  }

  getRequestId() {
    return this.activeRequestId;
  }

  isRequestActive(requestId) {
    return !this._destroyed && requestId === this.activeRequestId;
  }

  setMuted(muted) {
    this.muted = Boolean(muted);
    if (this.muted) {
      this.stopAllAudio("muted");
    }
  }

  setInterruptionEnabled(enabled) {
    this.interruptionEnabled = Boolean(enabled);
  }

  registerLlmController(ctrl) {
    if (this.activeLlmController && this.activeLlmController !== ctrl) {
      try { this.activeLlmController.abort(); } catch (e) {}
    }
    this.activeLlmController = ctrl;
  }

  clearLlmController(ctrl) {
    if (this.activeLlmController === ctrl) {
      this.activeLlmController = null;
    }
  }

  /**
   * Immediately stop all audio playback, abort pending TTS & LLM requests,
   * and advance the cancellation token so stale turns can never play.
   */
  stopAllAudio(reason = "stopped") {
    this.activeRequestId += 1;

    if (this.activeLlmController) {
      try { this.activeLlmController.abort(); } catch (e) {}
      this.activeLlmController = null;
    }

    if (this.activeTtsControllers.size > 0) {
      for (const ctrl of this.activeTtsControllers) {
        try { ctrl.abort(); } catch (e) {}
      }
      this.activeTtsControllers.clear();
    }

    if (this.currentSourceNode) {
      try {
        this.currentSourceNode.onended = null;
        this.currentSourceNode.stop();
        this.currentSourceNode.disconnect();
      } catch (e) {}
      this.currentSourceNode = null;
    }
    if (this._currentPlaybackDone) {
      const doneFn = this._currentPlaybackDone;
      this._currentPlaybackDone = null;
      doneFn();
    }

    if (typeof window !== "undefined" && "speechSynthesis" in window) {
      try { window.speechSynthesis.cancel(); } catch (e) {}
    }

    const wasPlaying = this.isPlaying;
    this.isPlaying = false;
    if (wasPlaying) {
      this.onPlaybackEnd(reason);
    }
    return this.activeRequestId;
  }

  async _ensurePlaybackContext() {
    if (typeof window === "undefined") return null;
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return null;
    if (!this.playbackCtx || this.playbackCtx.state === "closed") {
      this.playbackCtx = new AudioCtx();
    }
    if (this.playbackCtx.state === "suspended") {
      await this.playbackCtx.resume().catch(() => {});
    }
    return this.playbackCtx;
  }

  async _fetchTtsArrayBuffer(url, bodyObj, signal) {
    const resp = await authFetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(bodyObj),
      signal,
    });
    if (!resp.ok) return null;
    const buf = await resp.arrayBuffer();
    return buf && buf.byteLength > 0 ? buf : null;
  }

  /**
   * Fetch synthesized Kokoro (bm_george) WAV audio for a single sentence/chunk.
   * Returns { audioBuffer, text } or null if unavailable/cancelled/muted.
   */
  async prefetchSentenceAudio(text, requestId) {
    const clean = (text || "").replace(/[*#_`]/g, "").trim();
    if (!clean || this.muted || !this.isRequestActive(requestId)) {
      return null;
    }

    const ctrl = new AbortController();
    this.activeTtsControllers.add(ctrl);
    try {
      let arrayBuf = null;
      try {
        arrayBuf = await this._fetchTtsArrayBuffer(
          LOCAL_TTS_URL,
          { input: clean, speed: 1.0 },
          ctrl.signal
        );
      } catch (err) {
        if (err?.name === "AbortError") throw err;
      }

      if (!this.isRequestActive(requestId) || this.muted) {
        return null;
      }

      // Router /tts/stream also serves Kokoro bm_george if direct port 5000 failed
      if (!arrayBuf) {
        try {
          arrayBuf = await this._fetchTtsArrayBuffer(
            `${ROUTER_HTTP_BASE}/tts/stream`,
            { text: clean },
            ctrl.signal
          );
        } catch (err) {
          if (err?.name === "AbortError") throw err;
        }
      }

      if (!arrayBuf || !this.isRequestActive(requestId) || this.muted) {
        if (!arrayBuf && this.isRequestActive(requestId) && !this.muted && typeof this.onFallbackSpeak === "function") {
          return { fallbackText: clean, text: clean };
        }
        return null;
      }

      const ctx = await this._ensurePlaybackContext();
      if (!ctx || !this.isRequestActive(requestId) || this.muted) {
        return null;
      }

      const audioBuffer = await ctx.decodeAudioData(arrayBuf.slice(0));
      if (!this.isRequestActive(requestId) || this.muted) {
        return null;
      }
      return { audioBuffer, text: clean };
    } catch (err) {
      if (err?.name === "AbortError") {
        return null;
      }
      return null;
    } finally {
      this.activeTtsControllers.delete(ctrl);
    }
  }

  _trimAudioBufferSilence(ctx, audioBuffer) {
    if (
      !ctx ||
      typeof ctx.createBuffer !== "function" ||
      !audioBuffer ||
      typeof audioBuffer.getChannelData !== "function" ||
      !audioBuffer.sampleRate ||
      !audioBuffer.length ||
      audioBuffer.length < audioBuffer.sampleRate * 0.25
    ) {
      return audioBuffer;
    }

    const sr = audioBuffer.sampleRate;
    const len = audioBuffer.length;
    const threshold = 0.0035;
    const leadKeep = Math.floor(sr * 0.015);
    const tailKeep = Math.floor(sr * 0.065);

    let firstNonSilent = 0;
    let lastNonSilent = len - 1;
    const ch0 = audioBuffer.getChannelData(0);

    while (firstNonSilent < len && Math.abs(ch0[firstNonSilent]) < threshold) {
      firstNonSilent++;
    }
    while (lastNonSilent > firstNonSilent && Math.abs(ch0[lastNonSilent]) < threshold) {
      lastNonSilent--;
    }

    const start = Math.max(0, firstNonSilent - leadKeep);
    const end = Math.min(len, lastNonSilent + tailKeep + 1);
    const trimmedLen = end - start;
    if (trimmedLen <= Math.floor(sr * 0.15) || trimmedLen >= len - Math.floor(sr * 0.02)) {
      return audioBuffer;
    }

    const out = ctx.createBuffer(audioBuffer.numberOfChannels, trimmedLen, sr);
    for (let ch = 0; ch < audioBuffer.numberOfChannels; ch++) {
      const src = audioBuffer.getChannelData(ch);
      const dst = out.getChannelData(ch);
      dst.set(src.subarray(start, end));
    }
    return out;
  }

  _applyMicroFade(audioBuffer) {
    if (
      !audioBuffer ||
      typeof audioBuffer.getChannelData !== "function" ||
      !audioBuffer.sampleRate ||
      !audioBuffer.length
    ) {
      return;
    }
    const fadeInSamples = Math.min(Math.floor(audioBuffer.sampleRate * 0.004), Math.floor(audioBuffer.length * 0.1));
    const fadeOutSamples = Math.min(Math.floor(audioBuffer.sampleRate * 0.006), Math.floor(audioBuffer.length * 0.1));
    for (let ch = 0; ch < audioBuffer.numberOfChannels; ch++) {
      const data = audioBuffer.getChannelData(ch);
      for (let i = 0; i < fadeInSamples; i++) {
        data[i] *= i / fadeInSamples;
      }
      for (let i = 0; i < fadeOutSamples; i++) {
        const idx = data.length - 1 - i;
        data[idx] *= i / fadeOutSamples;
      }
    }
  }

  /**
   * Play a pre-fetched AudioBuffer or fallback text, enforcing single-playback
   * and natural conversational pacing between consecutive chunks.
   */
  async playPreparedAudio(prepared, requestId) {
    if (!prepared || this.muted || !this.isRequestActive(requestId)) {
      return;
    }

    if (prepared.fallbackText) {
      if (typeof this.onFallbackSpeak === "function") {
        await this.onFallbackSpeak(prepared.fallbackText, requestId);
      }
      return;
    }

    const { audioBuffer: rawAudioBuffer, text: chunkText } = prepared;
    if (!rawAudioBuffer) return;

    const ctx = await this._ensurePlaybackContext();
    if (!ctx || !this.isRequestActive(requestId) || this.muted) {
      return;
    }

    const audioBuffer = this._trimAudioBufferSilence(ctx, rawAudioBuffer);
    this._applyMicroFade(audioBuffer);
    this._currentPlayingText = chunkText || "";
    if (chunkText) {
      const now = Date.now();
      this._recentSpokenTexts.push({ text: chunkText, ts: now });
      if (this._recentSpokenTexts.length > 6) {
        this._recentSpokenTexts.shift();
      }
    }

    // Enforce strictly ONE active audio source at any instant
    if (this.currentSourceNode) {
      try {
        this.currentSourceNode.onended = null;
        this.currentSourceNode.stop();
        this.currentSourceNode.disconnect();
      } catch (e) {}
      this.currentSourceNode = null;
    }
    if (this._currentPlaybackDone) {
      const doneFn = this._currentPlaybackDone;
      this._currentPlaybackDone = null;
      doneFn();
    }

    await new Promise((resolve) => {
      if (!this.isRequestActive(requestId) || this.muted) {
        resolve();
        return;
      }

      const source = ctx.createBufferSource();
      source.buffer = audioBuffer;
      if (typeof this.connectOutputNode === "function") {
        this.connectOutputNode(source, ctx);
      } else {
        source.connect(ctx.destination);
      }

      this.currentSourceNode = source;
      if (!this.isPlaying) {
        this.isPlaying = true;
        this.onPlaybackStart();
      }

      let settled = false;
      const done = () => {
        if (settled) return;
        settled = true;
        this._lastPlaybackRequestId = requestId;
        this._lastPlaybackEndedAt = Date.now();
        this._lastPlayedText = chunkText || "";
        if (this.currentSourceNode === source) {
          this.currentSourceNode = null;
          if (this.isPlaying) {
            this.isPlaying = false;
            this.onPlaybackEnd("completed");
            if (this.micState === "listening") {
              this.onStateChange(VOICE_STATES.LISTENING);
            }
          }
        }
        if (this._currentPlaybackDone === done) {
          this._currentPlaybackDone = null;
        }
        try { source.disconnect(); } catch (e) {}
        resolve();
      };
      this._currentPlaybackDone = done;

      source.onended = done;
      try {
        source.start(0);
      } catch (e) {
        done();
      }
    });
  }

  /**
   * Start the single microphone + Deepgram STT WebSocket session.
   * Safe against repeated calls / rapid button clicks.
   */
  async startListening() {
    if (this._destroyed) return false;
    if (this.micState === "listening") return true;
    if (this.micStartPromise) return this.micStartPromise;

    this.micState = "starting";
    this.micStartPromise = (async () => {
      try {
        if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
          throw new Error("Microphone API unavailable in this environment");
        }

        const stream = await navigator.mediaDevices.getUserMedia({
          audio: {
            echoCancellation: true,
            noiseSuppression: true,
            autoGainControl: true,
            channelCount: 1,
          },
          video: false,
        });

        if (this.micState !== "starting" || this._destroyed) {
          stream.getTracks().forEach((t) => t.stop());
          return false;
        }

        const AudioCtx = window.AudioContext || window.webkitAudioContext;
        let ctx;
        try {
          ctx = new AudioCtx({ sampleRate: TARGET_SAMPLE_RATE });
        } catch (_) {
          ctx = new AudioCtx();
        }
        if (ctx.state === "suspended") {
          await ctx.resume().catch(() => {});
        }

        const ws = await this._connectSttWebSocket();

        if (this.micState !== "starting" || this._destroyed) {
          try { ws.close(); } catch (e) {}
          try { ctx.close(); } catch (e) {}
          stream.getTracks().forEach((t) => t.stop());
          return false;
        }

        const source = ctx.createMediaStreamSource(stream);
        const processor = ctx.createScriptProcessor(1024, 1, 1);

        processor.onaudioprocess = (event) => {
          if (this.micState !== "listening" || !this.sttWs || this.sttWs.readyState !== WebSocket.OPEN) {
            return;
          }
          // If interruption mode is disabled, do not stream mic audio while JARVIS is speaking
          if (!this.interruptionEnabled && this.isPlaying) {
            return;
          }
          const input = event.inputBuffer.getChannelData(0);
          const pcm16 = float32ToPcm16(input, ctx.sampleRate);
          if (pcm16.byteLength > 0) {
            this.sttWs.send(pcm16.buffer);
            this._lastAudioSentAt = Date.now();
          }
        };

        // Connect through near-zero gain node to avoid mic playback feedback while keeping graph active
        const silentGain = ctx.createGain();
        silentGain.gain.value = 0.00001;
        source.connect(processor);
        processor.connect(silentGain);
        silentGain.connect(ctx.destination);

        if (typeof this.onMicReady === "function") {
          try { this.onMicReady(source, ctx); } catch (e) {}
        }

        this._attachSttWsHandlers(ws);

        this.micStream = stream;
        this.micCtx = ctx;
        this.micSource = source;
        this.micProcessor = processor;
        this.sttWs = ws;
        this.micState = "listening";
        this.utteranceBuffer = "";
        this._wsReconnectAttempts = 0;
        this._lastAudioSentAt = Date.now();

        this.keepAliveTimer = setInterval(() => {
          if (this.sttWs && this.sttWs.readyState === WebSocket.OPEN) {
            if (Date.now() - this._lastAudioSentAt >= 3500) {
              try {
                this.sttWs.send(JSON.stringify({ type: "KeepAlive" }));
                this._lastAudioSentAt = Date.now();
              } catch (e) {}
            }
          }
        }, 3500);

        if (!this.isPlaying) {
          this.onStateChange(VOICE_STATES.LISTENING);
        }
        return true;
      } catch (err) {
        this.micState = "idle";
        this.onStateChange(VOICE_STATES.ERROR, err?.message || "Microphone error");
        this.onError(err?.message || "Microphone error");
        return false;
      } finally {
        this.micStartPromise = null;
      }
    })();

    return this.micStartPromise;
  }

  async _connectSttWebSocket() {
    const ws = new WebSocket(await withWsAuth(`${ROUTER_WS_BASE}/stt/ws`));
    ws.binaryType = "arraybuffer";
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("STT WebSocket connection timeout")), 6000);
      ws.onopen = () => {
        clearTimeout(timer);
        resolve();
      };
      ws.onerror = () => {
        clearTimeout(timer);
        reject(new Error("STT WebSocket connection failed"));
      };
    });
    return ws;
  }

  _attachSttWsHandlers(ws) {
    ws.onmessage = (evt) => this._handleDeepgramMessage(evt.data);
    ws.onerror = () => {
      this.onStateChange(VOICE_STATES.ERROR, "Voice recognition connection error");
      this.onError("Deepgram STT connection error");
    };
    ws.onclose = () => {
      if (this.sttWs !== ws) return;
      this.sttWs = null;
      if (this.micState === "listening" && !this._destroyed) {
        this._scheduleSttReconnect();
      }
    };
  }

  _scheduleSttReconnect() {
    if (this._sttDisabled || this._wsReconnectTimer || this.micState !== "listening" || this._destroyed) return;
    if (this._wsReconnectAttempts >= 4) {
      this.stopListening({ keepPlayback: true });
      return;
    }
    const delayMs = 800 * Math.pow(2, this._wsReconnectAttempts);
    this._wsReconnectAttempts += 1;
    this._wsReconnectTimer = setTimeout(async () => {
      this._wsReconnectTimer = null;
      if (this.micState !== "listening" || this._destroyed) return;
      try {
        const nextWs = await this._connectSttWebSocket();
        if (this.micState !== "listening" || this._destroyed) {
          try { nextWs.close(); } catch (_) {}
          return;
        }
        this._attachSttWsHandlers(nextWs);
        this.sttWs = nextWs;
        this._wsReconnectAttempts = 0;
        this._lastAudioSentAt = Date.now();
        if (!this.isPlaying) {
          this.onStateChange(VOICE_STATES.LISTENING);
        }
      } catch (_) {
        this._scheduleSttReconnect();
      }
    }, delayMs);
  }

  _isEchoOfJarvis(transcript) {
    const clean = (transcript || "").toLowerCase().replace(/[^a-z0-9 ]/g, "").trim();
    if (!clean || clean.length < 2) return false;
    const now = Date.now();
    const recentlySpeaking = this.isPlaying || (this._lastPlaybackEndedAt > 0 && now - this._lastPlaybackEndedAt < 1800);
    if (!recentlySpeaking) return false;

    const candidates = [];
    if (this._currentPlayingText) candidates.push(this._currentPlayingText);
    for (const item of this._recentSpokenTexts) {
      if (now - item.ts < 6000) candidates.push(item.text);
    }

    const cleanWords = new Set(clean.split(/\s+/).filter(Boolean));
    for (const raw of candidates) {
      const ref = (raw || "").toLowerCase().replace(/[^a-z0-9 ]/g, "").trim();
      if (!ref) continue;
      if (ref.includes(clean) && clean.length >= 3) return true;
      const refWords = new Set(ref.split(/\s+/).filter(Boolean));
      let overlap = 0;
      for (const w of cleanWords) {
        if (refWords.has(w)) overlap++;
      }
      if (cleanWords.size > 0 && overlap / cleanWords.size >= 0.7) return true;
    }
    return false;
  }

  _handleDeepgramMessage(rawData) {
    if (typeof rawData !== "string") return;
    let msg;
    try {
      msg = JSON.parse(rawData);
    } catch (e) {
      return;
    }

    if (msg.type === "error") {
      if (String(msg.error || "").toLowerCase().includes("disabled")) {
        this._sttDisabled = true;
        if (this._startWebSpeechFallback()) {
          return;
        }
      }
      this.onStateChange(VOICE_STATES.ERROR, msg.error || "STT error");
      this.onError(msg.error || "STT error");
      return;
    }

    if (msg.type === "SpeechStarted") {
      // Do not interrupt active playback on raw acoustic SpeechStarted (noise/clicks/echo);
      // only update visual listening state when idle.
      if (!(this.isPlaying || this.activeLlmController) && this.micState === "listening") {
        this.onStateChange(VOICE_STATES.LISTENING);
      }
      return;
    }

    if (msg.type === "UtteranceEnd") {
      if (this.utteranceBuffer.trim()) {
        this._emitFinalUtterance(this.utteranceBuffer);
        this.utteranceBuffer = "";
      }
      return;
    }

    if (msg.type === "Results") {
      const alt = msg.channel?.alternatives?.[0];
      const transcript = (alt?.transcript || "").trim();
      if (!transcript) {
        if (msg.speech_final && this.utteranceBuffer.trim()) {
          this._emitFinalUtterance(this.utteranceBuffer);
          this.utteranceBuffer = "";
        }
        return;
      }

      // Ignore speaker echo of JARVIS's own voice before checking barge-in keywords
      if (this._isEchoOfJarvis(transcript)) {
        return;
      }

      // While JARVIS is speaking/processing, only interrupt on explicit start-of-utterance
      // "stop" or "wait" (including interim results). All other speech finishes normally.
      if (this.isPlaying || this.activeLlmController) {
        this.utteranceBuffer = "";
        if (this.interruptionEnabled && /^(?:jarvis[, ]+)?(?:sir[, ]+)?(?:stop|wait)\b/i.test(transcript)) {
          this.stopAllAudio("interrupted");
          // Intentionally clear any half-finished words before "stop"/"wait" so they don't fire as a stray query.
          this.utteranceBuffer = "";
          this.onStateChange(VOICE_STATES.INTERRUPTED);
          this.onInterrupt();
        }
        return;
      }

      if (msg.is_final) {
        this.utteranceBuffer = this.utteranceBuffer
          ? `${this.utteranceBuffer} ${transcript}`.trim()
          : transcript;
        this.onInterimTranscript(this.utteranceBuffer);

        if (msg.speech_final) {
          this._emitFinalUtterance(this.utteranceBuffer);
          this.utteranceBuffer = "";
        }
      } else {
        const preview = this.utteranceBuffer
          ? `${this.utteranceBuffer} ${transcript}`.trim()
          : transcript;
        this.onInterimTranscript(preview);
      }
    }
  }

  _emitFinalUtterance(rawText) {
    const clean = (rawText || "").replace(/\s+/g, " ").trim();
    if (clean.length < 2) return;

    const now = Date.now();
    if (now - this.lastFinalAt < 2500 && isDuplicateTranscript(clean, this.lastFinalText)) {
      return;
    }
    this.lastFinalText = clean;
    this.lastFinalAt = now;
    this.onFinalTranscript(clean);
  }

  _startWebSpeechFallback() {
    const SpeechRec = window.SpeechRecognition || window.webkitSpeechRecognition;
    if (!SpeechRec || this.speechRecognition) return false;
    try {
      const rec = new SpeechRec();
      rec.continuous = true;
      rec.interimResults = true;
      rec.lang = "en-US";
      rec.onresult = (event) => {
        if (this.micState !== "listening" || this._destroyed) return;
        let interim = "";
        for (let i = event.resultIndex; i < event.results.length; i++) {
          const text = String(event.results[i][0]?.transcript || "").trim();
          if (!text) continue;
          if (event.results[i].isFinal) {
            this._emitFinalUtterance(text);
          } else {
            interim += (interim ? " " : "") + text;
          }
        }
        if (interim && !(this.isPlaying || this.activeLlmController)) {
          this.onInterimTranscript(interim);
        }
      };
      rec.onerror = () => {};
      rec.onend = () => {
        if (this.speechRecognition === rec && this.micState === "listening" && !this._destroyed) {
          try { rec.start(); } catch (_) {}
        }
      };
      rec.start();
      this.speechRecognition = rec;
      this.onStateChange(VOICE_STATES.LISTENING);
      return true;
    } catch (_) {
      return false;
    }
  }

  /**
   * Cleanly stop microphone capture and STT sessions.
   */
  stopListening({ keepPlayback = false } = {}) {
    if (this.micState === "idle") return;
    this.micState = "stopping";

    if (this.speechRecognition) {
      const rec = this.speechRecognition;
      this.speechRecognition = null;
      try {
        rec.onresult = null;
        rec.onerror = null;
        rec.onend = null;
        rec.stop();
      } catch (e) {}
    }

    if (this.keepAliveTimer) {
      clearInterval(this.keepAliveTimer);
      this.keepAliveTimer = null;
    }

    if (this._wsReconnectTimer) {
      clearTimeout(this._wsReconnectTimer);
      this._wsReconnectTimer = null;
    }

    if (this.sttWs) {
      const ws = this.sttWs;
      this.sttWs = null;
      try {
        ws.onopen = null;
        ws.onmessage = null;
        ws.onerror = null;
        ws.onclose = null;
        if (ws.readyState === WebSocket.OPEN) {
          ws.send(JSON.stringify({ type: "CloseStream" }));
        }
        ws.close();
      } catch (e) {}
    }

    if (this.micProcessor) {
      try {
        this.micProcessor.onaudioprocess = null;
        this.micProcessor.disconnect();
      } catch (e) {}
      this.micProcessor = null;
    }

    if (this.micSource) {
      try { this.micSource.disconnect(); } catch (e) {}
      this.micSource = null;
    }

    if (this.micCtx) {
      try { this.micCtx.close(); } catch (e) {}
      this.micCtx = null;
    }

    if (this.micStream) {
      try {
        this.micStream.getTracks().forEach((track) => track.stop());
      } catch (e) {}
      this.micStream = null;
    }

    if (!this._destroyed && !this.muted && this.utteranceBuffer && this.utteranceBuffer.trim()) {
      this._emitFinalUtterance(this.utteranceBuffer);
    }
    this.utteranceBuffer = "";
    this.micState = "idle";

    if (!keepPlayback && !this.isPlaying) {
      this.onStateChange(VOICE_STATES.IDLE);
    }
  }

  isListening() {
    return this.micState === "listening";
  }

  destroy() {
    if (this._destroyed) return;
    this._destroyed = true;
    this.stopAllAudio("destroyed");
    this.stopListening();
    if (this.playbackCtx && this.playbackCtx.state !== "closed") {
      try { this.playbackCtx.close(); } catch (e) {}
      this.playbackCtx = null;
    }
  }
}
