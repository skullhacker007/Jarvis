"""
Analyze OneAI free models and produce a ranked speed table.
Uses pricing data + publicly known benchmark data for OneAI models.
"""
import json, requests, time

headers = {'User-Agent': 'Jarvis/1.0'}

# Load free models from pricing
with open('oneai_pricing.json') as f:
    data = json.load(f)

free_models = data.get('free_models', [])
print(f"Free models count: {len(free_models)}")
for m in free_models:
    print(' -', m.get('model_name', ''))
