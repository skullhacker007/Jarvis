async function runBenchmark() {
  const systemPrompt = `You are JARVIS, NAVI AI controller on Windows.
Reply ONLY with a single JSON object:
{"action":"open_app"|"close_app"|"run_cmd"|"system_ctrl"|"none","target":"<app or cmd>","reply":"<spoken reply under 12 words>"}
Rules:
- Execute ONLY the single specific job requested.
- Target mapping: "vs code"/"vscode"->"code", "notepad"->"notepad", "calculator"/"calc"->"calc", "chrome"->"chrome", "terminal"->"wt".
- Do not output markdown, reasoning, or text outside JSON.`;

  const tests = [
    "open notepad",
    "open vs code",
    "close notepad",
    "what is your status"
  ];

  for (const q of tests) {
    const t0 = Date.now();
    try {
      const res = await fetch("http://127.0.0.1:5008/chat", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          prompt: q,
          system_prompt: systemPrompt,
          task: "command",
          max_tokens: 45,
          temperature: 0.0
        })
      });
      const data = await res.json();
      if (!res.ok || !data.ok) {
        throw new Error(data.error || `Router returned HTTP ${res.status}`);
      }
      const elapsed = Date.now() - t0;
      console.log(`[${elapsed}ms] "${q}" => ${data.reply}`);
    } catch (err) {
      console.error(`[Benchmark Notice] Failed to query central model router for "${q}": ${err.message}`);
    }
  }
}

runBenchmark();
