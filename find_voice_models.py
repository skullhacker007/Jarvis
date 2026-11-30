import json

with open('oneai_pricing.json') as f:
    data = json.load(f)

all_models = data.get('all', [])
free_models = data.get('free_models', [])

VOICE_KEYS = ['audio', 'voice', 'tts', 'speech', 'whisper', 'stt', 'sound', 'sonic', 'hear', 'realtime']

voice_all = [m for m in all_models if any(k in m.get('model_name','').lower() for k in VOICE_KEYS)]
voice_free = [m for m in free_models if any(k in m.get('model_name','').lower() for k in VOICE_KEYS)]

print("=== ALL Voice/Audio Models on OneAI ===")
for m in voice_all:
    name = m.get('model_name','')
    price = m.get('model_price', m.get('model_ratio', '?'))
    groups = m.get('enable_groups', [])
    is_free = ':free' in name or ('default' in groups and price == 0)
    tag = "[FREE]" if is_free else f"[PAID price={price}]"
    print(f"  {tag} {name}")

print()
print("=== FREE Voice Models ===")
if voice_free:
    for m in voice_free:
        print(" -", m.get('model_name',''))
else:
    print("  None with :free tag and voice keywords")

print()
# Also check if stepaudio is a voice model
step = [m for m in all_models if 'step' in m.get('model_name','').lower()]
print("=== Step/Audio models ===")
for m in step:
    print(" -", m.get('model_name',''), "| groups:", m.get('enable_groups',[])[:4])
