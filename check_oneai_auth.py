import requests

from config import Config


def main() -> int:
    if not Config.ONEAI_API_KEY or not Config.ONEAI_BASE_URL:
        print("OneAI is not configured in .env.local.")
        return 1

    endpoint = f"{Config.ONEAI_BASE_URL}/models"
    try:
        response = requests.get(
            endpoint,
            headers={"Authorization": f"Bearer {Config.ONEAI_API_KEY}"},
            timeout=10,
        )
    except requests.RequestException as error:
        print(f"Configured model catalog request failed: {error}")
        return 1

    print(f"Configured model catalog returned HTTP {response.status_code}.")
    if not response.ok:
        return 1

    try:
        payload = response.json()
    except ValueError as error:
        print(f"Configured model catalog returned invalid JSON: {error}")
        return 1

    entries = payload.get("data", payload.get("models", [])) if isinstance(payload, dict) else []
    model_ids = [
        item.get("id") or item.get("name")
        for item in entries
        if isinstance(item, dict) and (item.get("id") or item.get("name"))
    ] if isinstance(entries, list) else []
    print(f"Discovered {len(model_ids)} models.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
