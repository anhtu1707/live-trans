import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, onEvent } from '../services/api';
import { applyTranscriptEvents, emptyTranscript, fromSnapshot, type TranscriptState } from '../services/transcript';
import type {
  AudioSource,
  AudioSources,
  MetricsSnapshot,
  ModelFetchResult,
  OverlayConfig,
  PingResult,
  ProviderInfo,
  ProviderSettings,
  SessionStatus,
  Settings,
  ToastEvent,
  ToastItem,
  TranscriptEvent,
  TtsCheckResult,
} from '../types';

const defaultSession: SessionStatus = {
  phase: 'idle',
  sourceLabel: null,
  startedAtMs: null,
  error: null,
  warnings: [],
  audioWarning: null,
  sttLanguage: null,
  sttModelLanguages: [],
};

const defaultMetrics: MetricsSnapshot = {
  rms: 0,
  peak: 0,
  cpuPercent: 0,
  memoryMb: 0,
  sttLatencyMs: 0,
  mtLatencyMs: 0,
  ttsQueueDepth: 0,
  ttsSpeaking: false,
  ttsDropped: 0,
  droppedAudioSamples: 0,
  sessionElapsedSecs: 0,
  translationRequests: 0,
  translationErrors: 0,
};

export function errorText(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  if (error && typeof error === 'object' && 'message' in error) {
    const value = (error as { message?: unknown }).message;
    if (typeof value === 'string') return value;
  }
  return String(error);
}

export function useLiveTrans() {
  const [loaded, setLoaded] = useState(false);
  const [initError, setInitError] = useState<string | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [sources, setSources] = useState<AudioSources | null>(null);
  const [sourcesLoading, setSourcesLoading] = useState(false);
  const [providerCatalog, setProviderCatalog] = useState<ProviderInfo[]>([]);
  const [session, setSession] = useState<SessionStatus>(defaultSession);
  const [transcript, setTranscript] = useState<TranscriptState>(emptyTranscript);
  const [metrics, setMetrics] = useState<MetricsSnapshot>(defaultMetrics);
  const [modelLists, setModelLists] = useState<Record<string, ModelFetchResult>>({});
  const [modelLoading, setModelLoading] = useState<Record<string, boolean>>({});
  const [modelErrors, setModelErrors] = useState<Record<string, string | null>>({});
  const [pingResults, setPingResults] = useState<Record<string, PingResult>>({});
  const [pingLoading, setPingLoading] = useState<Record<string, boolean>>({});
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [overlayVisible, setOverlayVisible] = useState(false);
  const [ttsSpeaking, setTtsSpeaking] = useState(false);
  const [hotkeys, setHotkeys] = useState({
    toggleOverlay: 'Ctrl+Alt+Shift+O',
    toggleClickThrough: 'Ctrl+Alt+Shift+C',
  });
  const [appVersion, setAppVersion] = useState('0.1.0');
  const [dataDir, setDataDir] = useState('');
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [localBusy, setLocalBusy] = useState(false);

  const settingsRef = useRef<Settings | null>(null);
  const sessionRef = useRef<SessionStatus>(defaultSession);
  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const toastCounterRef = useRef(1);
  const pendingEventsRef = useRef<TranscriptEvent[]>([]);
  const rafRef = useRef<number | null>(null);
  const autoFetchAttemptedRef = useRef<Set<string>>(new Set());

  const addToast = useCallback((level: string, message: string) => {
    const id = toastCounterRef.current++;
    setToasts((previous) => [...previous, { id, level, message }]);
    window.setTimeout(() => {
      setToasts((previous) => previous.filter((toast) => toast.id !== id));
    }, 6500);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((previous) => previous.filter((toast) => toast.id !== id));
  }, []);

  const flushEvents = useCallback(() => {
    rafRef.current = null;
    const events = pendingEventsRef.current;
    pendingEventsRef.current = [];
    if (events.length > 0) {
      setTranscript((previous) => applyTranscriptEvents(previous, events));
    }
  }, []);

  const enqueueEvent = useCallback(
    (event: TranscriptEvent) => {
      pendingEventsRef.current.push(event);
      if (rafRef.current === null) {
        rafRef.current = requestAnimationFrame(flushEvents);
      }
    },
    [flushEvents],
  );

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    const setup = async () => {
      const registrations: Array<Promise<() => void>> = [
        onEvent<TranscriptEvent>('transcript-event', enqueueEvent),
        onEvent<SessionStatus>('session-status', (payload) => {
          sessionRef.current = payload;
          setSession(payload);
        }),
        onEvent<ToastEvent>('app-toast', (payload) => {
          addToast(payload.level || 'info', payload.message);
        }),
        onEvent<boolean>('overlay-visibility', (visible) => {
          setOverlayVisible(Boolean(visible));
        }),
        onEvent<OverlayConfig>('overlay-config', (config) => {
          setSettings((previous) => {
            if (!previous) return previous;
            const next = { ...previous, overlay: config };
            settingsRef.current = next;
            return next;
          });
        }),
        onEvent<boolean>('tts-state', (speaking) => {
          setTtsSpeaking(Boolean(speaking));
        }),
      ];
      const results = await Promise.allSettled(registrations);
      for (const result of results) {
        if (result.status === 'fulfilled') {
          if (disposed) {
            result.value();
          } else {
            unlisteners.push(result.value);
          }
        }
      }
      if (disposed) return;
      try {
        const bootstrap = await api.getBootstrap();
        if (disposed) return;
        settingsRef.current = bootstrap.settings;
        sessionRef.current = bootstrap.session;
        setSettings(bootstrap.settings);
        setSources(bootstrap.audioSources);
        setProviderCatalog(bootstrap.providerCatalog);
        setTranscript(fromSnapshot(bootstrap.transcript));
        setMetrics(bootstrap.metrics);
        setSession(bootstrap.session);
        setOverlayVisible(bootstrap.overlayVisible);
        setHotkeys(bootstrap.hotkeys);
        setAppVersion(bootstrap.appVersion);
        setDataDir(bootstrap.dataDir);
        setLoaded(true);
      } catch (error) {
        if (!disposed) {
          setInitError(errorText(error));
        }
      }
    };
    void setup();
    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
    };
  }, [addToast, enqueueEvent]);

  useEffect(() => {
    if (!loaded) return;
    const timer = window.setInterval(() => {
      api
        .getMetrics()
        .then((next) => setMetrics(next))
        .catch(() => undefined);
    }, 300);
    return () => window.clearInterval(timer);
  }, [loaded]);

  useEffect(() => {
    const theme = settings?.theme ?? 'dark';
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.colorScheme = theme;
  }, [settings?.theme]);

  const doSave = useCallback(
    async (next: Settings): Promise<Settings> => {
      try {
        const saved = await api.updateSettings(next);
        if (settingsRef.current === next) {
          settingsRef.current = saved;
          setSettings(saved);
        }
        return saved;
      } catch (error) {
        addToast('error', `Settings could not be saved: ${errorText(error)}`);
        throw error;
      }
    },
    [addToast],
  );

  const applySettings = useCallback(
    (next: Settings, immediate = false) => {
      settingsRef.current = next;
      setSettings(next);
      if (saveTimerRef.current !== null) {
        clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      if (immediate) {
        void doSave(next).catch(() => undefined);
      } else {
        saveTimerRef.current = setTimeout(() => {
          saveTimerRef.current = null;
          const current = settingsRef.current;
          if (current) void doSave(current).catch(() => undefined);
        }, 240);
      }
    },
    [doSave],
  );

  const saveNow = useCallback(
    async (override?: Settings): Promise<Settings> => {
      const next = override ?? settingsRef.current;
      if (!next) throw new Error('Settings are not loaded yet.');
      if (saveTimerRef.current !== null) {
        clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      if (override) {
        settingsRef.current = override;
        setSettings(override);
      }
      return doSave(next);
    },
    [doSave],
  );

  const cloneSettings = useCallback((): Settings => {
    const current = settingsRef.current;
    if (!current) throw new Error('Settings are not loaded yet.');
    return structuredClone(current);
  }, []);

  const patchSettings = useCallback(
    (mutator: (draft: Settings) => void, immediate = false) => {
      const next = cloneSettings();
      mutator(next);
      applySettings(next, immediate);
    },
    [applySettings, cloneSettings],
  );

  const refreshModels = useCallback(
    async (provider: string, force: boolean, silent = false): Promise<void> => {
      setModelLoading((previous) => ({ ...previous, [provider]: true }));
      setModelErrors((previous) => ({ ...previous, [provider]: null }));
      try {
        await saveNow();
        const result = await api.fetchModels(provider, force);
        setModelLists((previous) => ({ ...previous, [provider]: result }));
        setPingResults((previous) => ({
          ...previous,
          [provider]: { ok: true, latencyMs: result.latencyMs, error: null },
        }));
        const current = settingsRef.current;
        if (current) {
          const existing = current.translation.providers[provider]?.model?.trim() ?? '';
          if (!existing && result.models.length > 0) {
            const next = structuredClone(current);
            const entry: ProviderSettings =
              next.translation.providers[provider] ?? { baseUrl: '', apiKey: '', model: '' };
            entry.model = result.models[0] ?? '';
            next.translation.providers[provider] = entry;
            applySettings(next, true);
          }
        }
      } catch (error) {
        const message = errorText(error);
        setModelErrors((previous) => ({ ...previous, [provider]: message }));
        setPingResults((previous) => ({
          ...previous,
          [provider]: { ok: false, latencyMs: null, error: message },
        }));
        if (!silent) addToast('warning', `Model fetch failed: ${message}`);
      } finally {
        setModelLoading((previous) => ({ ...previous, [provider]: false }));
      }
    },
    [addToast, applySettings, saveNow],
  );

  const activeProvider = settings?.translation.provider;
  useEffect(() => {
    if (!activeProvider || providerCatalog.length === 0) return;
    if (autoFetchAttemptedRef.current.has(activeProvider)) return;
    autoFetchAttemptedRef.current.add(activeProvider);
    void refreshModels(activeProvider, false, true);
  }, [activeProvider, providerCatalog.length, refreshModels]);

  const pingProvider = useCallback(
    async (provider: string): Promise<void> => {
      setPingLoading((previous) => ({ ...previous, [provider]: true }));
      try {
        await saveNow();
        const result = await api.pingProvider(provider);
        setPingResults((previous) => ({ ...previous, [provider]: result }));
        if (!result.ok) {
          addToast('warning', `Connection test failed: ${result.error ?? 'unknown error'}`);
        }
      } catch (error) {
        const message = errorText(error);
        setPingResults((previous) => ({
          ...previous,
          [provider]: { ok: false, latencyMs: null, error: message },
        }));
        addToast('warning', `Connection test failed: ${message}`);
      } finally {
        setPingLoading((previous) => ({ ...previous, [provider]: false }));
      }
    },
    [addToast, saveNow],
  );

  const setProvider = useCallback(
    (provider: string) => {
      const next = cloneSettings();
      next.translation.provider = provider;
      const entry = next.translation.providers[provider] ?? { baseUrl: '', apiKey: '', model: '' };
      if (provider === 'local' && !entry.model.trim()) {
        entry.model = 'local';
      }
      next.translation.providers[provider] = entry;
      applySettings(next, true);
    },
    [applySettings, cloneSettings],
  );

  const setModel = useCallback(
    (provider: string, model: string) => {
      const next = cloneSettings();
      const entry = next.translation.providers[provider] ?? { baseUrl: '', apiKey: '', model: '' };
      entry.model = model;
      next.translation.providers[provider] = entry;
      applySettings(next, true);
    },
    [applySettings, cloneSettings],
  );

  const patchProvider = useCallback(
    (provider: string, patch: Partial<ProviderSettings>, immediate = false) => {
      const next = cloneSettings();
      const entry = next.translation.providers[provider] ?? { baseUrl: '', apiKey: '', model: '' };
      next.translation.providers[provider] = { ...entry, ...patch };
      if ('baseUrl' in patch || 'apiKey' in patch) {
        setModelLists((previous) => {
          if (!(provider in previous)) return previous;
          const copy = { ...previous };
          delete copy[provider];
          return copy;
        });
        setPingResults((previous) => {
          if (!(provider in previous)) return previous;
          const copy = { ...previous };
          delete copy[provider];
          return copy;
        });
        autoFetchAttemptedRef.current.delete(provider);
      }
      applySettings(next, immediate);
    },
    [applySettings, cloneSettings],
  );

  const restartIfRunning = useCallback(async () => {
    if (sessionRef.current.phase !== 'running') return;
    setLocalBusy(true);
    try {
      await saveNow();
      await api.stopSession();
      await api.startSession();
    } catch (error) {
      addToast('error', errorText(error));
    } finally {
      setLocalBusy(false);
    }
  }, [addToast, saveNow]);

  const setAudioSource = useCallback(
    async (source: AudioSource) => {
      if (sessionRef.current.phase === 'loading' || sessionRef.current.phase === 'stopping') return;
      const next = cloneSettings();
      next.audio.source = source;
      applySettings(next, true);
      await restartIfRunning();
    },
    [applySettings, cloneSettings, restartIfRunning],
  );

  const setSourceLanguage = useCallback(
    async (language: string) => {
      if (sessionRef.current.phase === 'loading' || sessionRef.current.phase === 'stopping') return;
      const next = cloneSettings();
      next.translation.sourceLanguage = language;
      applySettings(next, true);
      await restartIfRunning();
    },
    [applySettings, cloneSettings, restartIfRunning],
  );

  const setTargetLanguage = useCallback(
    (language: string) => {
      const next = cloneSettings();
      next.translation.targetLanguage = language;
      applySettings(next, true);
    },
    [applySettings, cloneSettings],
  );

  const setTtsEnabled = useCallback(
    async (enabled: boolean) => {
      const next = cloneSettings();
      next.tts.enabled = enabled;
      applySettings(next, true);
      try {
        await saveNow(next);
      } catch {
        // toast already shown by saveNow
      }
    },
    [applySettings, cloneSettings, saveNow],
  );

  const toggleOverlay = useCallback(async () => {
    try {
      const visible = await api.overlayToggle();
      setOverlayVisible(visible);
    } catch (error) {
      addToast('error', errorText(error));
    }
  }, [addToast]);

  const setOverlayVisibleAction = useCallback(
    async (show: boolean) => {
      try {
        const visible = await api.overlayShow(show);
        setOverlayVisible(visible);
      } catch (error) {
        addToast('error', errorText(error));
      }
    },
    [addToast],
  );

  const patchOverlay = useCallback(
    (patch: Partial<OverlayConfig>, immediate = false) => {
      const next = cloneSettings();
      next.overlay = { ...next.overlay, ...patch };
      applySettings(next, immediate);
    },
    [applySettings, cloneSettings],
  );

  const startSession = useCallback(async () => {
    if (localBusy) return;
    setLocalBusy(true);
    try {
      await saveNow();
      await api.startSession();
    } catch (error) {
      addToast('error', errorText(error));
    } finally {
      setLocalBusy(false);
    }
  }, [addToast, localBusy, saveNow]);

  const stopSession = useCallback(async () => {
    if (localBusy) return;
    setLocalBusy(true);
    try {
      await api.stopSession();
    } catch (error) {
      addToast('error', errorText(error));
    } finally {
      setLocalBusy(false);
    }
  }, [addToast, localBusy]);

  const clearTranscript = useCallback(async () => {
    try {
      await api.clearTranscript();
    } catch (error) {
      addToast('error', errorText(error));
    }
  }, [addToast]);

  const exportTranscript = useCallback(
    async (format: string): Promise<void> => {
      try {
        const path = await api.exportTranscript(format);
        if (path) {
          addToast('success', `Exported ${format.toUpperCase()} to ${path}`);
        }
      } catch (error) {
        addToast('error', errorText(error));
      }
    },
    [addToast],
  );

  const speakAgain = useCallback(
    async (text: string, targetLanguage?: string) => {
      try {
        await api.speakText(text, targetLanguage ?? settingsRef.current?.translation.targetLanguage, true);
      } catch (error) {
        addToast('error', errorText(error));
      }
    },
    [addToast],
  );

  const previewTts = useCallback(
    async (text: string) => {
      try {
        await api.speakText(text, settingsRef.current?.translation.targetLanguage, true);
      } catch (error) {
        addToast('error', errorText(error));
      }
    },
    [addToast],
  );

  const stopSpeaking = useCallback(async () => {
    try {
      await api.stopSpeaking();
    } catch (error) {
      addToast('error', errorText(error));
    }
  }, [addToast]);

  const checkTts = useCallback(async (): Promise<TtsCheckResult> => {
    try {
      await saveNow();
      return await api.checkTts();
    } catch (error) {
      return { ok: false, message: errorText(error) };
    }
  }, [saveNow]);

  const pickFile = useCallback(
    async (title: string, extensions: string[]): Promise<string | null> => {
      try {
        return await api.pickFile(title, extensions);
      } catch (error) {
        addToast('error', errorText(error));
        return null;
      }
    },
    [addToast],
  );

  const refreshSources = useCallback(async () => {
    setSourcesLoading(true);
    try {
      const next = await api.refreshAudioSources();
      setSources(next);
      if (next.warning) addToast('warning', next.warning);
    } catch (error) {
      addToast('error', errorText(error));
    } finally {
      setSourcesLoading(false);
    }
  }, [addToast]);

  const toggleTheme = useCallback(() => {
    const next = cloneSettings();
    next.theme = next.theme === 'dark' ? 'light' : 'dark';
    applySettings(next, true);
  }, [applySettings, cloneSettings]);

  const busy = localBusy || session.phase === 'loading' || session.phase === 'stopping';

  const currentProviderInfo = useMemo(
    () => providerCatalog.find((item) => item.id === settings?.translation.provider) ?? null,
    [providerCatalog, settings?.translation.provider],
  );

  return {
    loaded,
    initError,
    settings,
    sources,
    sourcesLoading,
    providerCatalog,
    currentProviderInfo,
    session,
    transcript,
    metrics,
    modelLists,
    modelLoading,
    modelErrors,
    pingResults,
    pingLoading,
    toasts,
    overlayVisible,
    ttsSpeaking,
    hotkeys,
    appVersion,
    dataDir,
    inspectorOpen,
    busy,
    setInspectorOpen,
    addToast,
    dismissToast,
    patchSettings,
    saveNow,
    refreshModels,
    pingProvider,
    setProvider,
    setModel,
    patchProvider,
    setAudioSource,
    setSourceLanguage,
    setTargetLanguage,
    setTtsEnabled,
    toggleOverlay,
    setOverlayVisible: setOverlayVisibleAction,
    patchOverlay,
    startSession,
    stopSession,
    clearTranscript,
    exportTranscript,
    speakAgain,
    previewTts,
    stopSpeaking,
    checkTts,
    pickFile,
    refreshSources,
    toggleTheme,
  };
}

export type LiveTransController = ReturnType<typeof useLiveTrans>;
