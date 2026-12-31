import { useEffect, useMemo, useRef, useState } from 'react';
import { Activity, ChevronDown, Loader2, RefreshCw, Search } from 'lucide-react';
import type { LiveTransController } from '../hooks/useLiveTrans';
import { filterModels, providerStatus } from '../services/providers';

interface Props {
  controller: LiveTransController;
}

export function ProviderModelSelector({ controller }: Props) {
  const settings = controller.settings!;
  const provider = settings.translation.provider;
  const providerInfo = controller.providerCatalog.find((item) => item.id === provider);
  const providerSettings = settings.translation.providers[provider] ?? {
    baseUrl: '',
    apiKey: '',
    model: '',
  };
  const selectedModel = providerSettings.model ?? '';
  const models = controller.modelLists[provider]?.models ?? [];
  const loading = Boolean(controller.modelLoading[provider]);
  const error = controller.modelErrors[provider] ?? null;
  const ping = controller.pingResults[provider];
  const pingLoading = Boolean(controller.pingLoading[provider]);
  const latency = ping?.latencyMs ?? controller.modelLists[provider]?.latencyMs ?? null;

  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const wrapRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setOpen(false);
    setQuery('');
  }, [provider]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpen(false);
    };
    document.addEventListener('mousedown', onPointerDown);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onPointerDown);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [open]);

  const filtered = useMemo(() => filterModels(models, query), [models, query]);
  const status = providerStatus({
    loading: loading || pingLoading,
    error,
    modelCount: models.length,
    latencyMs: latency,
    ok: ping ? ping.ok : null,
  });

  const pickModel = (model: string) => {
    controller.setModel(provider, model);
    setOpen(false);
    setQuery('');
    inputRef.current?.blur();
  };

  return (
    <div className="provider-selector">
      <div className="provider-select-wrap">
        <span className="field-caption">PROVIDER</span>
        <div className="select-shell compact">
          <select
            aria-label="Translation provider"
            value={provider}
            onChange={(event) => controller.setProvider(event.target.value)}
            disabled={controller.busy}
          >
            {controller.providerCatalog.map((item) => (
              <option key={item.id} value={item.id}>
                {item.name}
              </option>
            ))}
          </select>
          <ChevronDown size={13} strokeWidth={1.5} className="chevron" />
        </div>
      </div>

      <div className="model-select-wrap" ref={wrapRef}>
        <span className="field-caption">MODEL</span>
        <div className={`model-combo ${open ? 'open' : ''}`}>
          <span className="combo-search-icon">
            <Search size={13} strokeWidth={1.5} />
          </span>
          <input
            ref={inputRef}
            type="text"
            aria-label="Translation model"
            className="model-combo-input"
            value={open ? query : selectedModel}
            placeholder={open ? selectedModel || 'Search models' : selectedModel || 'Select model'}
            onFocus={() => {
              setOpen(true);
              setQuery('');
            }}
            onChange={(event) => {
              setQuery(event.target.value);
              setOpen(true);
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && filtered.length > 0) {
                event.preventDefault();
                const first = filtered[0];
                if (first) pickModel(first);
              }
            }}
            spellCheck={false}
          />
          <span
            className={`status-dot status-${status.state}`}
            title={status.label || providerInfo?.description || ''}
          />
          <button
            type="button"
            className="icon-btn small combo-action"
            title="Fetch models from provider"
            onClick={(event) => {
              event.stopPropagation();
              void controller.refreshModels(provider, true, false);
            }}
            disabled={loading}
          >
            <RefreshCw
              size={13}
              strokeWidth={1.5}
              className={loading ? 'spin' : ''}
            />
          </button>
          <button
            type="button"
            className="icon-btn small combo-action"
            title="Test connection and measure latency"
            onClick={(event) => {
              event.stopPropagation();
              void controller.pingProvider(provider);
            }}
            disabled={pingLoading}
          >
            <Activity
              size={13}
              strokeWidth={1.5}
              className={pingLoading ? 'pulse' : ''}
            />
          </button>
        </div>
        <div className="model-combo-meta" title={status.label}>
          {loading ? (
            <span className="meta-inline">
              <Loader2 size={11} strokeWidth={1.5} className="spin" /> Fetching models
            </span>
          ) : error ? (
            <span className="meta-inline danger">{error}</span>
          ) : selectedModel ? (
            <span className="meta-inline">
              {providerInfo?.name ?? provider}
              {latency !== null ? `  |  ${latency} ms` : ''}
              {models.length > 0 ? `  |  ${models.length} models` : ''}
            </span>
          ) : (
            <span className="meta-inline">No model selected</span>
          )}
        </div>

        {open && (
          <div className="popover model-popover" role="listbox" aria-label="Models">
            <div className="model-popover-head">
              <span className="popover-title">
                {providerInfo?.name ?? provider} models
              </span>
              <span className="muted mono">{filtered.length}</span>
            </div>
            <div className="model-list">
              {loading && filtered.length === 0 && (
                <div className="model-empty">
                  <Loader2 size={15} strokeWidth={1.5} className="spin" />
                  <span>Fetching models from {providerInfo?.defaultBaseUrl ?? provider}</span>
                </div>
              )}
              {!loading && error && filtered.length === 0 && (
                <div className="model-empty error-text">{error}</div>
              )}
              {!loading && !error && models.length === 0 && (
                <div className="model-empty">
                  No models loaded. Check the base URL and API key, then use refresh.
                </div>
              )}
              {!loading && models.length > 0 && filtered.length === 0 && (
                <div className="model-empty">No model matches "{query}".</div>
              )}
              {filtered.map((model) => (
                <button
                  key={model}
                  type="button"
                  role="option"
                  aria-selected={model === selectedModel}
                  className={`model-option ${model === selectedModel ? 'selected' : ''}`}
                  onClick={() => pickModel(model)}
                >
                  <span className="model-option-name">{model}</span>
                  {model === selectedModel && <span className="model-selected-tag">ACTIVE</span>}
                </button>
              ))}
            </div>
            {models.length > 0 && (
              <div className="model-popover-foot">
                <span>Selected per provider. Cache refresh TTL 5 minutes.</span>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
