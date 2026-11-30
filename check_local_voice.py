"""Check what local voice/TTS/STT assets are available in the Jarvis project."""
import os, json

PROJECT = r'C:\Users\Chowdary\Desktop\Project\Jarvis'

# Check voice folder
voice_dir = os.path.join(PROJECT, 'voice')
print("=== voice/ folder ===")
for f in sorted(os.listdir(voice_dir)):
    full = os.path.join(voice_dir, f)
    size = os.path.getsize(full) if os.path.isfile(full) else '<dir>'
    print(f"  {f}  ({size})")

# Check scripts folder for TTS
scripts_dir = os.path.join(PROJECT, 'scripts')
print("\n=== scripts/ folder ===")
for f in sorted(os.listdir(scripts_dir)):
    print(f"  {f}")

# Check models folder
models_dir = os.path.join(PROJECT, 'models')
print("\n=== models/ folder ===")
for root, dirs, files in os.walk(models_dir):
    for f in files:
        full = os.path.join(root, f)
        rel = os.path.relpath(full, models_dir)
        size = os.path.getsize(full)
        print(f"  {rel}  ({size/1024/1024:.1f} MB)")

# Check config.py for TTS/STT config
config_path = os.path.join(PROJECT, 'config.py')
print("\n=== TTS/STT in config.py ===")
with open(config_path) as f:
    for i, line in enumerate(f, 1):
        if any(k in line.lower() for k in ['tts','stt','voice','cartesia','kokoro','piper','deepgram','whisper','cartesia']):
            print(f"  L{i}: {line.rstrip()}")
