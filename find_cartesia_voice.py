"""Find a good JARVIS voice from Cartesia's 959 available voices."""
import os, requests, json

with open('.env.local') as f:
    env = {}
    for line in f:
        line = line.strip()
        if '=' in line and not line.startswith('#'):
            k, _, v = line.partition('=')
            env[k.strip()] = v.strip().strip("'").strip('"')

CARTESIA_KEY = env.get('CARTESIA_API_KEY', '')

r = requests.get(
    'https://api.cartesia.ai/voices',
    headers={'X-API-Key': CARTESIA_KEY, 'Cartesia-Version': '2024-06-10'},
    timeout=10
)
voices = r.json()

# Save all voices for reference
with open('cartesia_voices.json', 'w') as f:
    json.dump(voices, f, indent=2)
print(f"Total voices: {len(voices)}")

# Find good JARVIS-style voices (male, authoritative, assistant)
keywords = ['jarvis', 'male', 'deep', 'british', 'assistant', 'narrator', 'professional', 'authoritative', 'sonic']
print("\n=== Voices matching AI/assistant keywords ===")
matches = []
for v in voices:
    name = v.get('name', '').lower()
    desc = str(v.get('description', '')).lower()
    tags = str(v.get('tags', [])).lower()
    combined = name + ' ' + desc + ' ' + tags
    if any(k in combined for k in keywords):
        matches.append(v)
        print(f"  ID: {v.get('id')} | Name: {v.get('name')} | Tags: {v.get('tags', [])}")

print(f"\nFound {len(matches)} matching voices")

# Also list first 20 for overview
print("\n=== All voices (first 20) ===")
for v in voices[:20]:
    print(f"  {v.get('id')} | {v.get('name')} | lang={v.get('language','?')}")
