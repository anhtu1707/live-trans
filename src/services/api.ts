import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AudioSources,
  Bootstrap,
  ModelFetchResult,
  OverlayConfig,
  OverlayStatePayload,
  PingResult,
  Settings,
  TranscriptSnapshot,
  TtsCheckResult,
} from '../types';

export const api = {
  getBootstrap: () => invoke<Bootstrap>('get_bootstrap'),
  refreshAudioSources: () => invoke<AudioSources>('refresh_audio_sources'),
  startSession: () => invoke<void>('start_session'),
  stopSession: () => invoke<void>('stop_session'),
  getMetrics: () => invoke<import('../types').MetricsSnapshot>('get_metrics'),
  getTranscriptSnapshot: () => invoke<TranscriptSnapshot>('get_transcript_snapshot'),
  clearTranscript: () => invoke<void>('clear_transcript'),
  updateSettings: (settings: Settings) => invoke<Settings>('update_settings', { settings }),
  fetchModels: (provider: string, force: boolean) =>
    invoke<ModelFetchResult>('fetch_models', { provider, force }),
  pingProvider: (provider: string) => invoke<PingResult>('ping_provider', { provider }),
  speakText: (text: string, targetLanguage?: string, force = true) =>
    invoke<void>('speak_text', { text, targetLanguage, force }),
  stopSpeaking: () => invoke<void>('stop_speaking'),
  checkTts: () => invoke<TtsCheckResult>('check_tts'),
  overlayUpdateConfig: (config: OverlayConfig) =>
    invoke<OverlayConfig>('overlay_update_config', { config }),
  overlayToggle: () => invoke<boolean>('overlay_toggle'),
  overlayShow: (show: boolean) => invoke<boolean>('overlay_show', { show }),
  overlayState: () => invoke<OverlayStatePayload>('overlay_state'),
  overlayStartDrag: () => invoke<void>('overlay_start_drag'),
  pickFile: (title: string, extensions: string[]) =>
    invoke<string | null>('pick_file', { title, extensions }),
  exportTranscript: (format: string) =>
    invoke<string | null>('export_transcript', { format }),
  quitApp: () => invoke<void>('quit_app'),
};

export async function onEvent<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  return listen<T>(event, (eventPayload) => handler(eventPayload.payload));
}
