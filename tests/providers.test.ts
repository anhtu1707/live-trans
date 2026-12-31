import test from 'node:test';
import assert from 'node:assert/strict';
import { filterModels, providerStatus, selectedProviderConfig } from '../src/services/providers';

test('filterModels searches case-insensitively and preserves order', () => {
  const models = ['qwen2.5:7b', 'llama3.1:8b', 'Qwen2.5-Coder', 'mistral'];
  assert.deepEqual(filterModels(models, 'QWEN'), ['qwen2.5:7b', 'Qwen2.5-Coder']);
  assert.deepEqual(filterModels(models, '  '), models);
  assert.deepEqual(filterModels(models, 'missing'), []);
});

test('selectedProviderConfig uses default only when override is blank', () => {
  assert.equal(
    selectedProviderConfig('openai', '  ', 'https://api.openai.com/v1'),
    'https://api.openai.com/v1',
  );
  assert.equal(
    selectedProviderConfig('openai', 'http://localhost:1234/v1///', 'https://api.openai.com/v1'),
    'http://localhost:1234/v1',
  );
});

test('providerStatus prioritizes loading and error states', () => {
  assert.equal(providerStatus({ loading: true, error: 'bad' }).state, 'loading');
  assert.equal(providerStatus({ loading: false, error: 'bad' }).state, 'error');
  assert.equal(providerStatus({ loading: false, modelCount: 0 }).state, 'idle');
  const ok = providerStatus({ loading: false, modelCount: 12, latencyMs: 84 });
  assert.equal(ok.state, 'ok');
  assert.match(ok.label, /12 models/);
  assert.match(ok.label, /84 ms/);
  assert.equal(providerStatus({ loading: false, ok: false }).state, 'error');
});
