"""List voices returned by the configured Cartesia account."""

import requests

from config import Config


if not Config.CARTESIA_API_KEY:
    raise SystemExit("Cartesia is not configured in .env.local.")

response = requests.get(
    "https://api.cartesia.ai/voices",
    headers={
        "X-API-Key": Config.CARTESIA_API_KEY,
        "Cartesia-Version": "2024-06-10",
    },
    timeout=10,
)
response.raise_for_status()
voices = response.json()
if not isinstance(voices, list):
    raise RuntimeError("Cartesia returned an unexpected voice catalog.")

print(f"Discovered {len(voices)} voices.")
for voice in voices:
    if isinstance(voice, dict):
        print(f"{voice.get('id', '?')} | {voice.get('name', '?')}")
