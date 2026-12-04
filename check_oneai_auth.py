import requests

from config import Config


def main() -> int:
    providers = [
        ("FREEMODEL", Config.FREEMODEL_API_KEY, Config.FREEMODEL_BASE_URL),
        ("GROQ", Config.GROQ_API_KEY, Config.GROQ_BASE_URL),
        ("EXPLABS", Config.EXPLABS_API_KEY, Config.EXPLABS_BASE_URL),
        ("COARENA", Config.COARENA_API_KEY, Config.COARENA_BASE_URL),
    ]
    configured = [(name, key, url) for name, key, url in providers if key and url]
    if not configured:
        print("No model provider API key and base URL configured.")
        return 1

    name, api_key, base_url = configured[0]
    endpoint = f"{base_url}/models"
    try:
        response = requests.get(
            endpoint,
            headers={"Authorization": f"Bearer {api_key}"},
            timeout=10,
        )
    except requests.RequestException as error:
        print(f"{name} model catalog request failed: {error}")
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
