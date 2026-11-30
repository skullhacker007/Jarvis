"""Find the best JARVIS-style male English voice from Cartesia."""
import json

with open('cartesia_voices.json') as f:
    voices = json.load(f)

# Filter English-only, male-ish names, strong/narrator types
good_names = [
    'caspian', 'oracle', 'griffin', 'narrator', 'asher', 'podcaster',
    'sonic', 'deep', 'british', 'orator', 'night warden', 'elias',
    'carlo', 'nordic', 'lucas', 'storyteller', 'sebastian',
    'jarvis', 'ai', 'ember', 'moon', 'sonic english'
]

en_voices = [v for v in voices if v.get('language', 'en') == 'en']
print(f"English voices: {len(en_voices)}")

# Score each voice
scored = []
for v in en_voices:
    name_low = v.get('name', '').lower()
    score = 0
    for kw in good_names:
        if kw in name_low:
            score += 2
    if any(x in name_low for x in ['male', 'man', 'guy', 'narrator', 'deep']):
        score += 1
    scored.append((score, v))

scored.sort(key=lambda x: x[0], reverse=True)

print("\n=== Top 20 JARVIS-style voices ===")
for score, v in scored[:20]:
    print(f"  [{score}] {v.get('id')} | {v.get('name')}")

# Recommended
print("\n=== Recommended JARVIS voice ===")
for score, v in scored[:5]:
    print(f"  ID: {v.get('id')}")
    print(f"  Name: {v.get('name')}")
    print()
