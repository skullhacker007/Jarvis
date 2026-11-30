"""Check configured Deepgram and Cartesia credentials without printing secrets."""

import requests

from config import Config


def check_deepgram() -> None:
    if not Config.DEEPGRAM_API_KEY:
        print("Deepgram: not configured in .env.local.")
        return
    try:
        response = requests.get(
            "https://api.deepgram.com/v1/projects",
            headers={"Authorization": f"Token {Config.DEEPGRAM_API_KEY}"},
            timeout=10,
        )
    except requests.RequestException as error:
        print(f"Deepgram request failed: {error}")
        return

    print(f"Deepgram: HTTP {response.status_code}.")
    if response.ok:
        projects = response.json().get("projects", [])
        print(f"Discovered {len(projects)} projects.")


def check_cartesia() -> None:
    if not Config.CARTESIA_API_KEY:
        print("Cartesia: not configured in .env.local.")
        return
    try:
        response = requests.get(
            "https://api.cartesia.ai/voices",
            headers={
                "X-API-Key": Config.CARTESIA_API_KEY,
                "Cartesia-Version": "2024-06-10",
            },
            timeout=10,
        )
    except requests.RequestException as error:
        print(f"Cartesia request failed: {error}")
        return

    print(f"Cartesia: HTTP {response.status_code}.")
    if not response.ok:
        return
    voices = response.json()
    if not isinstance(voices, list):
        print("Cartesia returned an unexpected voice catalog.")
        return
    print(f"Discovered {len(voices)} voices.")
    if Config.CARTESIA_VOICE_ID:
        found = any(voice.get("id") == Config.CARTESIA_VOICE_ID for voice in voices if isinstance(voice, dict))
        print("Configured voice is available." if found else "Configured voice is not in the catalog.")


if __name__ == "__main__":
    check_deepgram()
    check_cartesia()
