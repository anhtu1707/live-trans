import { useEffect, useState, type ReactNode } from 'react';
import {
  Activity,
  AlertCircle,
  CheckCircle2,
  ChevronDown,
  Eye,
  EyeOff,
  FolderOpen,
  Layers,
  Loader2,
  RefreshCw,
  Volume2,
  X,
  XCircle,
} from 'lucide-react';
import type { LiveTransController } from '../hooks/useLiveTrans';
import { LANGUAGES } from '../services/languages';
import { percent } from '../services/format';
import type { TtsCheckResult } from '../types';

interface Props {
  controller: LiveTransController;
}

type TabId = 'audio' | 'providers' | 'speech' | 'tts' | 'overlay' | 'export';

const TABS: Array<{ id: TabId; label: string }> = [
  { id: 'audio', label: 'Audio' },
  { id: 'providers', label: 'Providers' },
  { id: 'speech', label: 'Speech' },
  { id: 'tts', label: 'TTS' },
  { id: 'overlay', label: 'Overlay' },
  { id: 'export', label: 'Export' },
];

const VIENEU_VOICES = [
  'hai_dang',
  'adam_bua',
  'thien_minh',
  'thien_tam_duc',
  'huu_duc',
  'minh_duc',
  'pham_tuyen',
  'quang_minh',
  'quoc_tuan',
  'thanh_binh',
  'tien_dat',
  'xuan_vinh',
  'truc_ly',
  'mai_anh',
  'ngoc_huyen',
  'bao_trang',
  'ha_my',
  'mai_chi',
  'ngoc_linh',
  'quynh_anh',
  'doan_trang',
  'quang_son',
  'ngoc_tran',
  'adam',
  'gia_huy',
  'minh_triet',
  'thai_son',
  'duc_tri',
  'thuy_dung',
  'kim_oanh',
  'kim_thanh',
  'my_duyen',
  'thuc_doan',
];

function Section({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <section className="inspector-section">
      <header>
        <h3>{title}</h3>
        {description && <p>{description}</p>}
      </header>
      <div className="section-body">{children}</div>
    </section>
  );
}

function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <label className="field">
      <span className="field-label">{label}</span>
      {children}
      {hint && <span className="field-hint">{hint}</span>}
    </label>
  );
}

function Toggle({
  label,
  description,
  checked,
  onChange,
  disabled,
}: {
  label: string;
  description?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <div className="toggle-row">
      <div className="toggle-text">
        <span className="toggle-label">{label}</span>
        {description && <span className="toggle-desc">{description}</span>}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        disabled={disabled}
        className={`switch ${checked ? 'on' : ''}`}
        onClick={() => onChange(!checked)}
      >
        <span className="switch-thumb" />
      </button>
    </div>
  );
}

function RangeField({
  label,
  value,
  min,
  max,
  step,
  display,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  display: string;
  onChange: (value: number) => void;
}) {
  const ratio = max === min ? 0 : ((value - min) / (max - min)) * 100;
  return (
    <div className="field range-field">
      <div className="range-head">
        <span className="field-label">{label}</span>
        <span className="range-value mono">{display}</span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
        style={{ ['--range-fill' as string]: `${ratio}%` }}
      />
    </div>
  );
}

function NumberField({
  label,
  value,
  min,
  max,
  step = 1,
  onChange,
  suffix,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (value: number) => void;
  suffix?: string;
}) {
  return (
    <Field label={label}>
      <div className="number-shell">
        <input
          type="number"
          min={min}
          max={max}
          step={step}
          value={Number.isFinite(value) ? value : min}
          onChange={(event) => {
            const next = Number(event.target.value);
            if (Number.isFinite(next)) onChange(Math.min(max, Math.max(min, next)));
          }}
        />
        {suffix && <span className="number-suffix">{suffix}</span>}
      </div>
    </Field>
  );
}

function SelectField({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: Array<{ value: string; label: string }>;
  onChange: (value: string) => void;
}) {
  return (
    <Field label={label}>
      <div className="select-shell full">
        <select value={value} onChange={(event) => onChange(event.target.value)}>
          {options.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
        <ChevronDown size={13} strokeWidth={1.5} className="chevron" />
      </div>
    </Field>
  );
}

function PathField({
  label,
  value,
  title,
  extensions,
  placeholder,
  onChange,
  onBrowse,
}: {
  label: string;
  value: string;
  title: string;
  extensions: string[];
  placeholder?: string;
  onChange: (value: string) => void;
  onBrowse: (title: string, extensions: string[]) => Promise<string | null>;
}) {
  const [browsing, setBrowsing] = useState(false);
  return (
    <Field label={label}>
      <div className="path-shell">
        <input
          type="text"
          value={value}
          placeholder={placeholder ?? "Auto-detect"}
          onChange={(event) => onChange(event.target.value)}
          spellCheck={false}
          className="mono path-input"
        />
        <button
          type="button"
          className="btn btn-small btn-outline"
          disabled={browsing}
          onClick={async () => {
            setBrowsing(true);
            try {
              const picked = await onBrowse(title, extensions);
              if (picked) onChange(picked);
            } finally {
              setBrowsing(false);
            }
          }}
        >
          {browsing ? (
            <Loader2 size={13} strokeWidth={1.5} className="spin" />
          ) : (
            <FolderOpen size={13} strokeWidth={1.5} />
          )}
          Browse
        </button>
      </div>
    </Field>
  );
}

export function SettingsPanel({ controller }: Props) {
  const settings = controller.settings!;
  const [tab, setTab] = useState<TabId>('audio');
  const [editingProvider, setEditingProvider] = useState(settings.translation.provider);
  const [showKey, setShowKey] = useState(false);
  const [ttsCheck, setTtsCheck] = useState<TtsCheckResult | null>(null);
  const [checkingTts, setCheckingTts] = useState(false);

  useEffect(() => {
    setEditingProvider(settings.translation.provider);
  }, [settings.translation.provider]);

  const providerInfo = controller.providerCatalog.find((item) => item.id === editingProvider);
  const providerConfig = settings.translation.providers[editingProvider] ?? {
    baseUrl: '',
    apiKey: '',
    model: '',
  };
  const providerModels = controller.modelLists[editingProvider];
  const providerLoading = Boolean(controller.modelLoading[editingProvider]);
  const providerError = controller.modelErrors[editingProvider];
  const providerPing = controller.pingResults[editingProvider];
  const providerPingLoading = Boolean(controller.pingLoading[editingProvider]);
  const activeSegments = controller.transcript.segments;
  const doneSegments = activeSegments.filter((s) => s.translationStatus === 'done').length;
  const errorSegments = activeSegments.filter((s) => s.translationStatus === 'error').length;

  const tts = settings.tts;
  const showFallbackOpenAi = tts.provider === 'openAiCompatible' || tts.fallback === 'openAiCompatible';
  const voices = VIENEU_VOICES.includes(tts.voice)
    ? VIENEU_VOICES
    : [tts.voice, ...VIENEU_VOICES].filter(Boolean);

  const runTtsCheck = async () => {
    setCheckingTts(true);
    try {
      setTtsCheck(await controller.checkTts());
    } finally {
      setCheckingTts(false);
    }
  };

  const previewSample =
    settings.translation.targetLanguage.toLowerCase().startsWith('vi')
      ? 'Xin chào. Đây là giọng đọc thử của Live Trans.'
      : 'This is a Live Trans voice preview.';

  return (
    <aside className="inspector">
      <div className="inspector-header">
        <div>
          <span className="inspector-kicker">CONFIGURATION</span>
          <h2>Inspector</h2>
        </div>
        <button
          type="button"
          className="icon-btn"
          onClick={() => controller.setInspectorOpen(false)}
          title="Close inspector"
          aria-label="Close inspector"
        >
          <X size={16} strokeWidth={1.5} />
        </button>
      </div>
      <div className="inspector-tabs" role="tablist">
        {TABS.map((item) => (
          <button
            key={item.id}
            type="button"
            role="tab"
            aria-selected={tab === item.id}
            className={tab === item.id ? 'active' : ''}
            onClick={() => setTab(item.id)}
          >
            {item.label}
          </button>
        ))}
      </div>
      <div className="inspector-body">
        {tab === 'audio' && (
          <>
            <Section
              title="Capture input"
              description="Audio is downmixed to mono and resampled to 16 kHz float32 before TinyASR. The input meter reflects the post-gain, post-gate signal."
            >
              <div className="readout-card">
                <span className="readout-label">CURRENT SOURCE</span>
                <span className="readout-value">
                  {settings.audio.source.kind === 'mic'
                    ? settings.audio.source.deviceId
                      ? settings.audio.source.name
                      : 'Default microphone'
                    : settings.audio.source.kind === 'app'
                      ? settings.audio.source.name
                      : 'System audio'}
                </span>
                <span className="readout-sub">
                  {settings.audio.source.kind === 'app'
                    ? 'WASAPI process-tree loopback on Windows, PulseAudio/PipeWire stream on Linux.'
                    : settings.audio.source.kind === 'mic'
                      ? 'OS native input through cpal.'
                      : 'Default output loopback monitor.'}
                </span>
              </div>
              <RangeField
                label="Input gain"
                value={settings.audio.gainDb}
                min={-24}
                max={24}
                step={1}
                display={`${settings.audio.gainDb > 0 ? '+' : ''}${settings.audio.gainDb} dB`}
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.audio.gainDb = value;
                  })
                }
              />
              <RangeField
                label="Noise gate threshold"
                value={settings.audio.noiseGateDb}
                min={-90}
                max={-10}
                step={1}
                display={
                  settings.audio.noiseGateDb <= -90
                    ? 'Off'
                    : `${settings.audio.noiseGateDb} dBFS`
                }
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.audio.noiseGateDb = value;
                  })
                }
              />
              <Toggle
                label="Mute capture while TTS speaks"
                description="Feedback guard: suppresses input while translated speech is playing so the output is not captured and retranslated."
                checked={settings.tts.micDucking}
                onChange={(checked) =>
                  controller.patchSettings(
                    (draft) => {
                      draft.tts.micDucking = checked;
                    },
                    true,
                  )
                }
              />
              <Toggle
                label="Fall back to system audio"
                description="When a selected application exits or its loopback cannot be opened, capture the default output instead and surface a warning."
                checked={settings.audio.appFallbackSystem}
                onChange={(checked) =>
                  controller.patchSettings(
                    (draft) => {
                      draft.audio.appFallbackSystem = checked;
                    },
                    true,
                  )
                }
              />
            </Section>

            <Section
              title="STT tuning"
              description="TinyASR includes Silero VAD end-of-turn detection. These controls tune CPU use and the additional pre-STT energy gate."
            >
              <Toggle
                label="Low CPU mode"
                description="Reduces decoder work on low-power machines. Streaming text remains greedy; full-context re-decodes are cheaper."
                checked={settings.audio.sttLowCpu}
                onChange={(checked) =>
                  controller.patchSettings(
                    (draft) => {
                      draft.audio.sttLowCpu = checked;
                    },
                    true,
                  )
                }
              />
              <SelectField
                label="Beam width (full-context pass)"
                value={String(settings.audio.sttBeam)}
                options={[
                  { value: '1', label: '1 - Greedy, fastest' },
                  { value: '2', label: '2 - Fast' },
                  { value: '4', label: '4 - Default balance' },
                  { value: '8', label: '8 - Highest accuracy, slower' },
                ]}
                onChange={(value) =>
                  controller.patchSettings(
                    (draft) => {
                      draft.audio.sttBeam = Number(value);
                    },
                    true,
                  )
                }
              />
              <NumberField
                label="TinyASR worker threads"
                value={settings.audio.sttThreads}
                min={1}
                max={32}
                suffix="threads"
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.audio.sttThreads = value;
                  })
                }
              />
              <p className="inline-note">
                Restart the session after changing source, source language, beam width, low CPU mode,
                or thread count.
              </p>
            </Section>
          </>
        )}

        {tab === 'providers' && (
          <>
            <Section
              title="Provider connection"
              description="Credentials and base URLs are stored per provider. The selected model is saved separately for each provider."
            >
              <SelectField
                label="Editing provider"
                value={editingProvider}
                options={controller.providerCatalog.map((item) => ({
                  value: item.id,
                  label: `${item.name}${item.id === settings.translation.provider ? '  (active)' : ''}`,
                }))}
                onChange={setEditingProvider}
              />
              {providerInfo && (
                <div className="readout-card subtle">
                  <span className="readout-label">ADAPTER</span>
                  <span className="readout-value mono">{providerInfo.adapter}</span>
                  <span className="readout-sub">{providerInfo.description}</span>
                </div>
              )}
              <Field
                label="Base URL"
                hint={`Default: ${providerInfo?.defaultBaseUrl ?? ''}`}
              >
                <input
                  type="text"
                  value={providerConfig.baseUrl}
                  placeholder={providerInfo?.defaultBaseUrl ?? ''}
                  spellCheck={false}
                  className="mono"
                  onChange={(event) =>
                    controller.patchProvider(
                      editingProvider,
                      { baseUrl: event.target.value },
                      false,
                    )
                  }
                />
              </Field>
              <Field
                label="API key"
                hint={
                  providerInfo?.requiresApiKey
                    ? 'Required by this provider. Stored in the local application config file.'
                    : 'Optional for local or compatible endpoints. Stored locally.'
                }
              >
                <div className="secret-shell">
                  <input
                    type={showKey ? 'text' : 'password'}
                    value={providerConfig.apiKey}
                    placeholder={providerInfo?.requiresApiKey ? 'sk-...' : 'Not required'}
                    spellCheck={false}
                    autoComplete="off"
                    className="mono"
                    onChange={(event) =>
                      controller.patchProvider(
                        editingProvider,
                        { apiKey: event.target.value },
                        false,
                      )
                    }
                  />
                  <button
                    type="button"
                    className="icon-btn small"
                    onClick={() => setShowKey((value) => !value)}
                    title={showKey ? 'Hide API key' : 'Show API key'}
                  >
                    {showKey ? (
                      <EyeOff size={14} strokeWidth={1.5} />
                    ) : (
                      <Eye size={14} strokeWidth={1.5} />
                    )}
                  </button>
                </div>
              </Field>
              <Field
                label="Selected model"
                hint="Auto-fetch reads /models with a 5 minute cache. You can also type a model id manually."
              >
                <input
                  type="text"
                  value={providerConfig.model}
                  placeholder="Model id"
                  spellCheck={false}
                  className="mono"
                  onChange={(event) =>
                    controller.patchProvider(
                      editingProvider,
                      { model: event.target.value },
                      false,
                    )
                  }
                />
              </Field>
              <div className="button-row">
                <button
                  type="button"
                  className="btn btn-small btn-outline"
                  disabled={providerLoading}
                  onClick={() => void controller.refreshModels(editingProvider, true, false)}
                >
                  <RefreshCw
                    size={13}
                    strokeWidth={1.5}
                    className={providerLoading ? 'spin' : ''}
                  />
                  Fetch models
                </button>
                <button
                  type="button"
                  className="btn btn-small btn-outline"
                  disabled={providerPingLoading}
                  onClick={() => void controller.pingProvider(editingProvider)}
                >
                  <Activity
                    size={13}
                    strokeWidth={1.5}
                    className={providerPingLoading ? 'pulse' : ''}
                  />
                  Ping
                </button>
              </div>
              <div className="provider-result">
                {providerLoading && (
                  <span className="meta-inline">
                    <Loader2 size={12} strokeWidth={1.5} className="spin" /> Fetching models
                  </span>
                )}
                {providerError && (
                  <span className="meta-inline danger">
                    <AlertCircle size={12} strokeWidth={1.5} /> {providerError}
                  </span>
                )}
                {!providerLoading && !providerError && providerModels && (
                  <span className="meta-inline ok">
                    <CheckCircle2 size={12} strokeWidth={1.5} /> {providerModels.models.length}{' '}
                    models  |  {providerModels.latencyMs} ms
                    {providerModels.cached ? '  |  cached' : ''}
                  </span>
                )}
                {providerPing && (
                  <span className={`meta-inline ${providerPing.ok ? 'ok' : 'danger'}`}>
                    {providerPing.ok ? (
                      <CheckCircle2 size={12} strokeWidth={1.5} />
                    ) : (
                      <XCircle size={12} strokeWidth={1.5} />
                    )}
                    {providerPing.ok
                      ? `Ping ${providerPing.latencyMs ?? 0} ms`
                      : providerPing.error ?? 'Connection failed'}
                  </span>
                )}
              </div>
            </Section>

            <Section
              title="Streaming translation"
              description="Final segments translate immediately. Draft previews are debounced and cancelled when newer speech arrives."
            >
              <Toggle
                label="Translate partial drafts"
                description="Shows a low-latency preview of unfinished speech. Disable to save CPU and provider calls on slower machines."
                checked={settings.translation.partialEnabled}
                onChange={(checked) =>
                  controller.patchSettings(
                    (draft) => {
                      draft.translation.partialEnabled = checked;
                    },
                    true,
                  )
                }
              />
              <RangeField
                label="Partial debounce"
                value={settings.translation.partialDebounceMs}
                min={150}
                max={2000}
                step={50}
                display={`${settings.translation.partialDebounceMs} ms`}
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.translation.partialDebounceMs = value;
                  })
                }
              />
              <RangeField
                label="Temperature"
                value={settings.translation.temperature}
                min={0}
                max={1}
                step={0.05}
                display={settings.translation.temperature.toFixed(2)}
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.translation.temperature = value;
                  })
                }
              />
              <NumberField
                label="Final translation retries"
                value={settings.translation.maxRetries}
                min={0}
                max={5}
                suffix="retries"
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.translation.maxRetries = value;
                  })
                }
              />
              <div className="language-pair-note">
                <span className="mono">{settings.translation.sourceLanguage.toUpperCase()}</span>
                <span>
                  {LANGUAGES.find((item) => item.code === settings.translation.sourceLanguage)
                    ?.name ?? settings.translation.sourceLanguage}
                </span>
                <span className="muted">to</span>
                <span className="mono">{settings.translation.targetLanguage.toUpperCase()}</span>
                <span>
                  {LANGUAGES.find((item) => item.code === settings.translation.targetLanguage)
                    ?.name ?? settings.translation.targetLanguage}
                </span>
              </div>
            </Section>
          </>
        )}

        {tab === 'speech' && (
          <>
            <Section
              title="TinyASR models"
              description="Leave paths empty to auto-detect in PATH, the app data folder, application resources, or next to the app. When a path is set, it acts as an explicit override. Model files are recognized as .tzf and Silero VAD as .onnx."
            >
              <PathField
                label="TinyASR library"
                placeholder="Auto-detect in PATH, app data, resources, next to app"
                value={settings.stt.libraryPath}
                title="Select TinyASR runtime library"
                extensions={['dll', 'so', 'dylib']}
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.stt.libraryPath = value;
                  })
                }
                onBrowse={controller.pickFile}
              />
              <PathField
                label="ASR model (.tzf)"
                placeholder="Auto-detect from source language"
                value={settings.stt.asrModelPath}
                title="Select TinyASR recognizer model"
                extensions={['tzf']}
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.stt.asrModelPath = value;
                  })
                }
                onBrowse={controller.pickFile}
              />
              <PathField
                label="Silero VAD model (.onnx)"
                placeholder="Auto-detect (silero_vad.onnx)"
                value={settings.stt.vadModelPath}
                title="Select Silero VAD model"
                extensions={['onnx']}
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.stt.vadModelPath = value;
                  })
                }
                onBrowse={controller.pickFile}
              />
              <Field
                label="Context / jargon hints"
                hint="Names, product terms, or acronyms passed to TinyASR context biasing for full-context re-decodes."
              >
                <textarea
                  rows={2}
                  value={settings.stt.jargonContext}
                  placeholder="Example: Live Trans, TinyASR, VieNeu-TTS"
                  onChange={(event) =>
                    controller.patchSettings((draft) => {
                      draft.stt.jargonContext = event.target.value;
                    })
                  }
                />
              </Field>
              <div className="readout-card subtle">
                <span className="readout-label">APP DATA DIRECTORY</span>
                <span className="readout-value mono small">{controller.dataDir}</span>
                {controller.session.sttModelLanguages.length > 0 && (
                  <span className="readout-sub">
                    Session model languages: {controller.session.sttModelLanguages.join(', ')}
                  </span>
                )}
              </div>
              <p className="inline-note">
                When the source language changes, Live Trans finishes the current session and rotates
                to a clean TinyASR session for the new language.
              </p>
            </Section>
          </>
        )}

        {tab === 'tts' && (
          <>
            <Section
              title="Text-to-speech"
              description="Translated final segments can be spoken through a FIFO queue with backpressure. VieNeu-TTS-Rust is preferred for Vietnamese targets; other targets use the fallback provider."
            >
              <SelectField
                label="TTS provider"
                value={tts.provider}
                options={[
                  { value: 'vieneu', label: 'VieNeu-TTS-Rust (local, Vietnamese)' },
                  { value: 'openAiCompatible', label: 'OpenAI-compatible TTS endpoint' },
                  { value: 'system', label: 'System speech engine' },
                ]}
                onChange={(value) =>
                  controller.patchSettings(
                    (draft) => {
                      draft.tts.provider = value as typeof draft.tts.provider;
                    },
                    true,
                  )
                }
              />

              {tts.provider === 'vieneu' && (
                <>
                  <PathField
                    label="VieNeu binary"
                    placeholder="Auto-detect in PATH, app data, resources, next to app"
                    value={tts.vieneuPath}
                    title="Select VieNeu-TTS binary"
                    extensions={['exe', '']}
                    onChange={(value) =>
                      controller.patchSettings((draft) => {
                        draft.tts.vieneuPath = value;
                      })
                    }
                    onBrowse={controller.pickFile}
                  />
                  <Toggle
                    label="Start VieNeu server automatically"
                    description="Runs the auto-detected or configured VieNeu binary with the selected host, port, and model when the first sentence is spoken."
                    checked={tts.autoSpawn}
                    onChange={(checked) =>
                      controller.patchSettings(
                        (draft) => {
                          draft.tts.autoSpawn = checked;
                        },
                        true,
                      )
                    }
                  />
                  <div className="field-grid two">
                    <Field label="Server host">
                      <input
                        type="text"
                        value={tts.host}
                        spellCheck={false}
                        className="mono"
                        onChange={(event) =>
                          controller.patchSettings((draft) => {
                            draft.tts.host = event.target.value;
                          })
                        }
                      />
                    </Field>
                    <NumberField
                      label="Server port"
                      value={tts.port}
                      min={1}
                      max={65535}
                      onChange={(value) =>
                        controller.patchSettings((draft) => {
                          draft.tts.port = value;
                        })
                      }
                    />
                  </div>
                  <SelectField
                    label="VieNeu model"
                    value={tts.vieneuModel}
                    options={[
                      { value: 'q8', label: 'q8 - compact GGUF, low RAM' },
                      { value: 'base', label: 'base - 48 kHz, highest quality' },
                      { value: 'nano', label: 'nano - 24 kHz, minimal RAM' },
                      { value: 'enhanced', label: 'enhanced - refined voice' },
                    ]}
                    onChange={(value) =>
                      controller.patchSettings(
                        (draft) => {
                          draft.tts.vieneuModel = value;
                        },
                        true,
                      )
                    }
                  />
                  <SelectField
                    label="Voice"
                    value={tts.voice}
                    options={voices.map((voice) => ({ value: voice, label: voice }))}
                    onChange={(value) =>
                      controller.patchSettings(
                        (draft) => {
                          draft.tts.voice = value;
                        },
                        true,
                      )
                    }
                  />
                  <RangeField
                    label="Speech speed"
                    value={tts.speed}
                    min={0.5}
                    max={2}
                    step={0.05}
                    display={`${tts.speed.toFixed(2)}x`}
                    onChange={(value) =>
                      controller.patchSettings((draft) => {
                        draft.tts.speed = value;
                      })
                    }
                  />
                </>
              )}

              {tts.provider === 'system' && (
                <p className="inline-note">
                  Windows uses SAPI through System.Speech. Linux uses espeak-ng or espeak when
                  installed. No network access is required.
                </p>
              )}

              <RangeField
                label="Output volume"
                value={tts.volume}
                min={0}
                max={1}
                step={0.05}
                display={percent(tts.volume)}
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.tts.volume = value;
                  })
                }
              />
              <SelectField
                label="Queue policy"
                value={tts.policy}
                options={[
                  { value: 'fifo', label: 'FIFO - drop newest when pending queue is full' },
                  { value: 'dropOld', label: 'Drop oldest pending - keep latest backlog' },
                  { value: 'replaceLatest', label: 'Replace latest - interrupt current and keep newest' },
                ]}
                onChange={(value) =>
                  controller.patchSettings(
                    (draft) => {
                      draft.tts.policy = value as typeof draft.tts.policy;
                    },
                    true,
                  )
                }
              />
              <NumberField
                label="Max pending sentences"
                value={tts.maxPending}
                min={1}
                max={16}
                suffix="items"
                onChange={(value) =>
                  controller.patchSettings((draft) => {
                    draft.tts.maxPending = value;
                  })
                }
              />
              <SelectField
                label="Fallback provider"
                value={tts.fallback}
                options={[
                  { value: 'none', label: 'None' },
                  { value: 'openAiCompatible', label: 'OpenAI-compatible TTS endpoint' },
                  { value: 'system', label: 'System speech engine' },
                ]}
                onChange={(value) =>
                  controller.patchSettings(
                    (draft) => {
                      draft.tts.fallback = value as typeof draft.tts.fallback;
                    },
                    true,
                  )
                }
              />
            </Section>

            {showFallbackOpenAi && (
              <Section
                title="OpenAI-compatible TTS endpoint"
                description="Used when selected directly, for non-Vietnamese targets with VieNeu, or when the primary provider fails."
              >
                <Field label="Base URL">
                  <input
                    type="text"
                    value={tts.fallbackBaseUrl}
                    placeholder="https://api.openai.com/v1"
                    spellCheck={false}
                    className="mono"
                    onChange={(event) =>
                      controller.patchSettings((draft) => {
                        draft.tts.fallbackBaseUrl = event.target.value;
                      })
                    }
                  />
                </Field>
                <Field label="API key">
                  <input
                    type="password"
                    value={tts.fallbackApiKey}
                    placeholder="sk-..."
                    spellCheck={false}
                    autoComplete="off"
                    className="mono"
                    onChange={(event) =>
                      controller.patchSettings((draft) => {
                        draft.tts.fallbackApiKey = event.target.value;
                      })
                    }
                  />
                </Field>
                <div className="field-grid two">
                  <Field label="Model">
                    <input
                      type="text"
                      value={tts.fallbackModel}
                      spellCheck={false}
                      className="mono"
                      onChange={(event) =>
                        controller.patchSettings((draft) => {
                          draft.tts.fallbackModel = event.target.value;
                        })
                      }
                    />
                  </Field>
                  <Field label="Voice">
                    <input
                      type="text"
                      value={tts.fallbackVoice}
                      spellCheck={false}
                      className="mono"
                      onChange={(event) =>
                        controller.patchSettings((draft) => {
                          draft.tts.fallbackVoice = event.target.value;
                        })
                      }
                    />
                  </Field>
                </div>
              </Section>
            )}

            <Section title="TTS actions">
              <div className="button-row">
                <button
                  type="button"
                  className="btn btn-small btn-outline"
                  onClick={() => void runTtsCheck()}
                  disabled={checkingTts}
                >
                  {checkingTts ? (
                    <Loader2 size={13} strokeWidth={1.5} className="spin" />
                  ) : (
                    <Activity size={13} strokeWidth={1.5} />
                  )}
                  Check VieNeu status
                </button>
                <button
                  type="button"
                  className="btn btn-small btn-outline"
                  onClick={() => void controller.previewTts(previewSample)}
                >
                  <Volume2 size={13} strokeWidth={1.5} />
                  Test voice
                </button>
                {controller.ttsSpeaking && (
                  <button
                    type="button"
                    className="btn btn-small btn-danger-outline"
                    onClick={() => void controller.stopSpeaking()}
                  >
                    Stop speaking
                  </button>
                )}
              </div>
              {ttsCheck && (
                <div className={`provider-result ${ttsCheck.ok ? 'ok' : 'warn'}`}>
                  <span className={`meta-inline ${ttsCheck.ok ? 'ok' : 'warn'}`}>
                    {ttsCheck.ok ? (
                      <CheckCircle2 size={12} strokeWidth={1.5} />
                    ) : (
                      <AlertCircle size={12} strokeWidth={1.5} />
                    )}
                    {ttsCheck.message}
                  </span>
                </div>
              )}
              <p className="inline-note">
                Feedback guard is {tts.micDucking ? 'enabled' : 'disabled'}:{' '}
                {tts.micDucking
                  ? 'capture is muted while TTS audio plays.'
                  : 'capture stays live while TTS plays and may cause an echo loop.'}
              </p>
            </Section>
          </>
        )}

        {tab === 'overlay' && (
          <>
            <Section
              title="Floating overlay"
              description="The overlay is a frameless, transparent, always-on-top window. Positions can be dragged from its header unless locked."
            >
              <div className="button-row">
                <button
                  type="button"
                  className="btn btn-small btn-outline"
                  onClick={() => void controller.setOverlayVisible(!controller.overlayVisible)}
                >
                  <Layers size={13} strokeWidth={1.5} />
                  {controller.overlayVisible ? 'Hide overlay' : 'Show overlay'}
                </button>
              </div>
              <Toggle
                label="Lock position"
                description="Disables dragging from the overlay header while keeping the window visible."
                checked={settings.overlay.locked}
                onChange={(checked) => controller.patchOverlay({ locked: checked }, true)}
              />
              <Toggle
                label="Click-through"
                description={`Mouse events pass through the overlay. Toggle with ${controller.hotkeys.toggleClickThrough}.`}
                checked={settings.overlay.clickThrough}
                onChange={(checked) => controller.patchOverlay({ clickThrough: checked }, true)}
              />
              <RangeField
                label="Visible segments"
                value={settings.overlay.lines}
                min={1}
                max={6}
                step={1}
                display={`${settings.overlay.lines} line${settings.overlay.lines > 1 ? 's' : ''}`}
                onChange={(value) => controller.patchOverlay({ lines: value })}
              />
              <RangeField
                label="Font size"
                value={settings.overlay.fontSize}
                min={12}
                max={48}
                step={1}
                display={`${settings.overlay.fontSize} px`}
                onChange={(value) => controller.patchOverlay({ fontSize: value })}
              />
              <RangeField
                label="Background opacity"
                value={settings.overlay.backgroundOpacity}
                min={0}
                max={1}
                step={0.02}
                display={percent(settings.overlay.backgroundOpacity)}
                onChange={(value) => controller.patchOverlay({ backgroundOpacity: value })}
              />
              <SelectField
                label="Text mode"
                value={settings.overlay.mode}
                options={[
                  { value: 'bilingual', label: 'Bilingual - source and translation' },
                  { value: 'translation', label: 'Translation only' },
                  { value: 'source', label: 'Source only' },
                ]}
                onChange={(value) =>
                  controller.patchOverlay({ mode: value as typeof settings.overlay.mode }, true)
                }
              />
              <RangeField
                label="Overlay width"
                value={settings.overlay.width}
                min={480}
                max={1400}
                step={20}
                display={`${settings.overlay.width} px`}
                onChange={(value) => controller.patchOverlay({ width: value })}
              />
            </Section>
            <Section title="Global shortcuts">
              <div className="shortcut-list">
                <div className="shortcut-row">
                  <span>Show or hide overlay</span>
                  <kbd>{controller.hotkeys.toggleOverlay}</kbd>
                </div>
                <div className="shortcut-row">
                  <span>Toggle click-through</span>
                  <kbd>{controller.hotkeys.toggleClickThrough}</kbd>
                </div>
              </div>
              <p className="inline-note">
                When click-through is active the overlay ignores mouse input. Use the shortcut to
                turn it off again before dragging or locking the overlay.
              </p>
            </Section>
          </>
        )}

        {tab === 'export' && (
          <>
            <Section title="Session summary">
              <div className="stat-grid">
                <div className="stat-box">
                  <span className="stat-value mono">{activeSegments.length}</span>
                  <span className="stat-label">Segments</span>
                </div>
                <div className="stat-box">
                  <span className="stat-value mono">{doneSegments}</span>
                  <span className="stat-label">Translated</span>
                </div>
                <div className="stat-box">
                  <span className={`stat-value mono ${errorSegments > 0 ? 'danger-text' : ''}`}>
                    {errorSegments}
                  </span>
                  <span className="stat-label">Errors</span>
                </div>
                <div className="stat-box">
                  <span className="stat-value mono">{controller.metrics.translationRequests}</span>
                  <span className="stat-label">Requests</span>
                </div>
              </div>
            </Section>
            <Section
              title="Export transcript"
              description="Only finalized segments are exported. Draft text and in-flight translations are excluded."
            >
              <div className="button-row wrap">
                <button
                  type="button"
                  className="btn btn-small btn-outline"
                  onClick={() => void controller.exportTranscript('srt')}
                  disabled={activeSegments.length === 0}
                >
                  Export SRT
                </button>
                <button
                  type="button"
                  className="btn btn-small btn-outline"
                  onClick={() => void controller.exportTranscript('txt')}
                  disabled={activeSegments.length === 0}
                >
                  Export TXT
                </button>
                <button
                  type="button"
                  className="btn btn-small btn-outline"
                  onClick={() => void controller.exportTranscript('json')}
                  disabled={activeSegments.length === 0}
                >
                  Export JSON
                </button>
              </div>
              <div className="button-row">
                <button
                  type="button"
                  className="btn btn-small btn-danger-outline"
                  onClick={() => void controller.clearTranscript()}
                  disabled={activeSegments.length === 0 && !controller.transcript.draft}
                >
                  Clear transcript
                </button>
              </div>
            </Section>
            <Section title="Application">
              <div className="readout-card subtle">
                <span className="readout-label">VERSION</span>
                <span className="readout-value mono">{controller.appVersion}</span>
                <span className="readout-sub mono">{controller.dataDir}</span>
              </div>
            </Section>
          </>
        )}
      </div>
    </aside>
  );
}
