"""Test Deepgram and Cartesia API keys are valid and responsive."""
import os, re, requests, json

# Load .env.local
env = {}
with open('.env.local') as f:
    for line in f:
        line = line.strip()
        if '=' in line and not line.startswith('#'):
            k, _, v = line.partition('=')
            env[k.strip()] = v.strip().strip("'").strip('"')

DEEPGRAM_KEY = env.get('DEEPGRAM_API_KEY', '')
CARTESIA_KEY = env.get('CARTESIA_API_KEY', '')
CARTESIA_VOICE_ID = env.get('CARTESIA_VOICE_ID', 'a0e99841-438c-4a64-b679-ae501e7d6091')

print("=== DEEPGRAM ===")
try:
    r = requests.get(
        'https://api.deepgram.com/v1/projects',
        headers={'Authorization': f'Token {DEEPGRAM_KEY}'},
        timeout=10
    )
    if r.status_code == 200:
        d = r.json()
        projects = d.get('projects', [])
        print(f"  Status: OK (200)")
        print(f"  Projects: {len(projects)}")
        if projects:
            print(f"  Project: {projects[0].get('name','?')}")
    else:
        print(f"  Status: {r.status_code} - {r.text[:200]}")
except Exception as e:
    print(f"  ERROR: {e}")

print()
print("=== CARTESIA ===")
try:
    # Check voices endpoint
    r = requests.get(
        'https://api.cartesia.ai/voices',
        headers={
            'X-API-Key': CARTESIA_KEY,
            'Cartesia-Version': '2024-06-10'
        },
        timeout=10
    )
    if r.status_code == 200:
        voices = r.json()
        count = len(voices) if isinstance(voices, list) else '?'
        print(f"  Status: OK (200)")
        print(f"  Available voices: {count}")
        # Find voice matching default ID
        if isinstance(voices, list):
            match = next((v for v in voices if v.get('id') == CARTESIA_VOICE_ID), None)
            if match:
                print(f"  Default voice: {match.get('name','?')} (ID: {CARTESIA_VOICE_ID})")
            else:
                print(f"  Default voice ID {CARTESIA_VOICE_ID} not found in list")
                print(f"  First 3 voices: {[v.get('name','?') for v in voices[:3]]}")
    else:
        print(f"  Status: {r.status_code} - {r.text[:200]}")
except Exception as e:
    print(f"  ERROR: {e}")

print()
print("=== CONFIG DEFAULTS ===")
print(f"  CARTESIA_VOICE_ID in config.py: a0e99841-438c-4a64-b679-ae501e7d6091")
print(f"  CARTESIA_VOICE_ID in .env.local: {CARTESIA_VOICE_ID or 'NOT SET (using config default)'}")
