export function filterModels(models: string[], query: string): string[] {
  const needle = query.trim().toLowerCase();
  if (!needle) {
    return models;
  }
  return models.filter((model) => model.toLowerCase().includes(needle));
}

export function selectedProviderConfig(
  provider: string,
  baseUrl: string,
  defaultBaseUrl: string,
): string {
  const trimmed = baseUrl.trim().replace(/\/+$/, '');
  return trimmed || defaultBaseUrl;
}

export function displayEndpoint(baseUrl: string, defaultBaseUrl: string): string {
  return selectedProviderConfig('', baseUrl, defaultBaseUrl);
}

export interface ProviderStatus {
  state: 'idle' | 'loading' | 'ok' | 'error';
  label: string;
}

export function providerStatus(input: {
  loading: boolean;
  error?: string | null;
  modelCount?: number;
  latencyMs?: number | null;
  ok?: boolean | null;
}): ProviderStatus {
  if (input.loading) {
    return { state: 'loading', label: 'Fetching models' };
  }
  if (input.error) {
    return { state: 'error', label: input.error };
  }
  if (input.ok === false) {
    return { state: 'error', label: 'Connection failed' };
  }
  if (typeof input.modelCount === 'number' && input.modelCount > 0) {
    return {
      state: 'ok',
      label:
        typeof input.latencyMs === 'number'
          ? `${input.modelCount} models  |  ${input.latencyMs} ms`
          : `${input.modelCount} models`,
    };
  }
  if (typeof input.latencyMs === 'number') {
    return { state: 'ok', label: `${input.latencyMs} ms` };
  }
  return { state: 'idle', label: 'Not fetched' };
}
