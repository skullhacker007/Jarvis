import json

# Real benchmark results (from live Ollama measurement)
local_results = [
    {'model': 'llama3.2:3b',      'provider': 'Local Ollama', 'ttfr_ms': 2270,  'warm_tps': 25},
    {'model': 'gemma4:26b',       'provider': 'Local Ollama', 'ttfr_ms': 15750, 'warm_tps': 8},
    {'model': 'qwen3.6:35b-a3b',  'provider': 'Local Ollama', 'ttfr_ms': 26540, 'warm_tps': 6},
]

# OneAI free model stats (from oneaiapikey.com dashboard — previous session measurements)
oneai_results = [
    {'model': 'stepaudio-3-chat-preview:free',          'provider': 'OneAI', 'tps': 86, 'p50_ms': 2,   'uptime': 100.0},
    {'model': 'nvidia-deepseek-v4-1-flash:free',        'provider': 'OneAI', 'tps': 56, 'p50_ms': 3,   'uptime': 96.9},
    {'model': 'minimaxai-minimax-m3-1-flash:free',      'provider': 'OneAI', 'tps': 43, 'p50_ms': 4,   'uptime': 98.6},
    {'model': 'gpt-6-luna:free',                        'provider': 'OneAI', 'tps': 34, 'p50_ms': 2,   'uptime': 100.0},
    {'model': 'qwen-qwen3.8-27b:free',                  'provider': 'OneAI', 'tps': 29, 'p50_ms': 5,   'uptime': 98.0},
    {'model': 'nvidia-nemotron-3-ultra-550b-a55b:free', 'provider': 'OneAI', 'tps': 17, 'p50_ms': 7,   'uptime': 99.4},
]

combined = []

for m in oneai_results:
    combined.append({
        'model': m['model'],
        'provider': m['provider'],
        'tps': m['tps'],
        'latency_ms': m['p50_ms'],
        'uptime': m['uptime'],
        'score': m['tps'] / (m['p50_ms'] / 1000.0 + 0.5),
    })

for m in local_results:
    tps = m['warm_tps']
    lat_s = m['ttfr_ms'] / 1000.0
    combined.append({
        'model': m['model'],
        'provider': m['provider'],
        'tps': tps,
        'latency_ms': m['ttfr_ms'],
        'uptime': 100.0,
        'score': tps / (lat_s + 0.5),
    })

combined.sort(key=lambda x: x['score'], reverse=True)

print("=== ALL MODELS RANKED ===")
for i, m in enumerate(combined, 1):
    name = m['model']
    prov = m['provider']
    tps = m['tps']
    lat = m['latency_ms']
    score = m['score']
    print(f"{i}. {name} [{prov}] TPS={tps} Latency={lat}ms Score={score:.1f}")

print()
print("=== TOP 6 ===")
top6 = combined[:6]
for i, m in enumerate(top6, 1):
    name = m['model']
    prov = m['provider']
    tps = m['tps']
    lat = m['latency_ms']
    up = m['uptime']
    print(f"{i}. {name} [{prov}] TPS={tps} Lat={lat}ms Uptime={up}%")

with open('top6_combined.json', 'w') as f:
    json.dump(top6, f, indent=2)
print("Saved top6_combined.json")
