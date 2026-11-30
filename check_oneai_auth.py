import requests, json, re

headers = {'User-Agent': 'Jarvis/1.0'}

env = {}
with open('.env.local') as f:
    for line in f:
        line = line.strip()
        if '=' in line and not line.startswith('#'):
            k, _, v = line.partition('=')
            env[k.strip()] = v.strip().strip("'").strip('"')

apikey = env.get('ONEAI_API_KEY', '')
print('API key found:', bool(apikey))
if apikey:
    masked = apikey[:8] + '...' + apikey[-4:]
    print('Key (masked):', masked)

auth_headers = {**headers, 'Authorization': f'Bearer {apikey}'}

# Try the uptime kuma endpoint and other public endpoints
endpoints = [
    ('https://oneaiapikey.com/api/channel', auth_headers),
    ('https://oneaiapikey.com/api/model?p=0', auth_headers),
]
for ep, h in endpoints:
    try:
        r = requests.get(ep, headers=h, timeout=10)
        print(f'{ep} -> {r.status_code}')
        if r.status_code == 200:
            print('  Preview:', r.text[:400])
    except Exception as e:
        print(f'{ep} -> ERROR: {e}')

# Check if uptime kuma is configured
try:
    r2 = requests.get('https://oneaiapikey.com/api/status', timeout=10, headers=headers)
    d = r2.json().get('data', {})
    uk = d.get('uptime_kuma_enabled', False)
    print('Uptime Kuma enabled:', uk)
    server = d.get('server_address', '')
    print('Server address:', server)
except Exception as e:
    print('Status check error:', e)
