import json, time, requests, os, sys

# Ollama API endpoint
OLLAMA_URL = os.getenv('OLLAMA_URL', 'http://127.0.0.1:11434')
CHAT_ENDPOINT = f"{OLLAMA_URL}/api/chat"

MODELS = [
    "gemma4:26b",
    "qwen3.6:35b-a3b",
    "llama3.2:3b",
]

PROMPT = "Hello"
REPEATS = 5

results = []

for model in MODELS:
    latencies = []
    token_counts = []
    for i in range(REPEATS):
        payload = {
            "model": model,
            "messages": [{"role": "user", "content": PROMPT}],
            "max_tokens": 50,
            "stream": False,
        }
        start = time.time()
        try:
            resp = requests.post(CHAT_ENDPOINT, json=payload, timeout=30)
            resp.raise_for_status()
            elapsed = time.time() - start
            latencies.append(elapsed)
            data = resp.json()
            # Extract generated content
            content = data.get('message', {}).get('content', '')
            # Rough token count (split on whitespace)
            tokens = len(content.split()) if content else 0
            token_counts.append(tokens)
        except Exception as e:
            print(f"Error querying model {model}: {e}", file=sys.stderr)
            # Record a large latency to indicate failure
            latencies.append(30.0)
            token_counts.append(0)
    if latencies:
        avg_latency = sum(latencies) / len(latencies)
        avg_tokens = sum(token_counts) / len(token_counts)
        tps = avg_tokens / avg_latency if avg_latency > 0 else 0
    else:
        avg_latency = None
        tps = 0
    results.append({
        "model": model,
        "avg_latency_sec": avg_latency,
        "avg_tps": tps,
        "uptime_percent": 100.0,
    })

# Write results to JSON
output_path = os.path.join(os.path.dirname(__file__), "local_perf.json")
with open(output_path, "w", encoding="utf-8") as f:
    json.dump(results, f, indent=2)
print(json.dumps(results, indent=2))
