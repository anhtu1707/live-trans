export type AudioSource =
  | { kind: 'mic'; deviceId: string; name: string }
  | { kind: 'app'; processId: number; name: string }
  | { kind: 'system' };

export interface AudioSourceInfo {
  id: string;
  kind: 'mic' | 'app' | 'system';
  name: string;
  detail: string | null;
  processId: number | null;
  isDefault: boolean;
  activeAudio: boolean | null;
}

export interface AudioSources {
  microphones: AudioSourceInfo[];
  applications: AudioSourceInfo[];
  system: AudioSourceInfo | null;
  platform: string;
  loopbackSupported: boolean;
  perAppSupported: boolean;
  perAppNote: string | null;
  warning: string | null;
}

export interface AudioSettings {
  source: AudioSource;
  gainDb: number;
  noiseGateDb: number;
  appFallbackSystem: boolean;
  sttLowCpu: boolean;
  sttBeam: number;
  sttThreads: number;
}

export interface SttSettings {
  libraryPath: string;
  asrModelPath: string;
  vadModelPath: string;
  jargonContext: string;
}

export interface ProviderSettings {
  baseUrl: string;
  apiKey: string;
  model: string;
}

export interface TranslationSettings {
  provider: string;
  sourceLanguage: string;
  targetLanguage: string;
  providers: Record<string, ProviderSettings>;
  partialEnabled: boolean;
  partialDebounceMs: number;
  temperature: number;
  maxRetries: number;
}

export type TtsPolicy = 'fifo' | 'dropOld' | 'replaceLatest';
export type TtsProviderKind = 'vieneu' | 'openAiCompatible' | 'system';
export type TtsFallback = 'none' | 'openAiCompatible' | 'system';

export interface TtsSettings {
  enabled: boolean;
  provider: TtsProviderKind;
  vieneuPath: string;
  autoSpawn: boolean;
  host: string;
  port: number;
  vieneuModel: string;
  voice: string;
  speed: number;
  volume: number;
  policy: TtsPolicy;
  maxPending: number;
  fallback: TtsFallback;
  fallbackBaseUrl: string;
  fallbackApiKey: string;
  fallbackModel: string;
  fallbackVoice: string;
  micDucking: boolean;
}

export type OverlayMode = 'bilingual' | 'translation' | 'source';

export interface OverlayConfig {
  lines: number;
  fontSize: number;
  backgroundOpacity: number;
  mode: OverlayMode;
  clickThrough: boolean;
  locked: boolean;
  width: number;
  height: number;
}

export interface Settings {
  theme: 'dark' | 'light';
  audio: AudioSettings;
  stt: SttSettings;
  translation: TranslationSettings;
  tts: TtsSettings;
  overlay: OverlayConfig;
}

export interface ProviderInfo {
  id: string;
  name: string;
  defaultBaseUrl: string;
  requiresApiKey: boolean;
  supportsModelFetch: boolean;
  adapter: string;
  description: string;
}

export interface Segment {
  id: number;
  start: number;
  end: number;
  source: string;
  sourceStatus: string;
  translation: string;
  translationStatus: 'pending' | 'streaming' | 'done' | 'error' | string;
  translationRevision: number;
  latencyMs: number | null;
  provider: string | null;
  model: string | null;
  error: string | null;
  createdAtMs: number;
}

export interface Draft {
  text: string;
  translation: string;
  translationStatus: 'disabled' | 'debouncing' | 'streaming' | 'done' | 'error' | string;
  revision: number;
  error: string | null;
}

export interface TranscriptSnapshot {
  segments: Segment[];
  draft: Draft | null;
}

export type TranscriptEvent =
  | { kind: 'reset' }
  | { kind: 'segment'; segment: Segment }
  | { kind: 'draft'; draft: Draft | null }
  | { kind: 'eou'; at: number };

export interface SessionStatus {
  phase: 'idle' | 'loading' | 'running' | 'stopping' | 'error' | string;
  sourceLabel: string | null;
  startedAtMs: number | null;
  error: string | null;
  warnings: string[];
  audioWarning: string | null;
  sttLanguage: string | null;
  sttModelLanguages: string[];
}

export interface MetricsSnapshot {
  rms: number;
  peak: number;
  cpuPercent: number;
  memoryMb: number;
  sttLatencyMs: number;
  mtLatencyMs: number;
  ttsQueueDepth: number;
  ttsSpeaking: boolean;
  ttsDropped: number;
  droppedAudioSamples: number;
  sessionElapsedSecs: number;
  translationRequests: number;
  translationErrors: number;
}

export interface HotkeyInfo {
  toggleOverlay: string;
  toggleClickThrough: string;
}

export interface Bootstrap {
  settings: Settings;
  providerCatalog: ProviderInfo[];
  audioSources: AudioSources;
  transcript: TranscriptSnapshot;
  metrics: MetricsSnapshot;
  session: SessionStatus;
  overlayVisible: boolean;
  appVersion: string;
  dataDir: string;
  hotkeys: HotkeyInfo;
}

export interface OverlayStatePayload {
  config: OverlayConfig;
  transcript: TranscriptSnapshot;
  visible: boolean;
}

export interface ModelFetchResult {
  provider: string;
  models: string[];
  latencyMs: number;
  fetchedAt: number;
  cached: boolean;
}

export interface PingResult {
  ok: boolean;
  latencyMs: number | null;
  error: string | null;
}

export interface ToastEvent {
  level: 'info' | 'success' | 'warning' | 'error' | string;
  message: string;
}

export interface TtsCheckResult {
  ok: boolean;
  message: string;
}

export interface ToastItem {
  id: number;
  level: string;
  message: string;
}
