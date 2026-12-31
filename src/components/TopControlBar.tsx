import {
  ArrowRight,
  AudioLines,
  ChevronDown,
  Layers,
  Loader2,
  Moon,
  Play,
  SlidersHorizontal,
  Square,
  Sun,
  Volume2,
  VolumeX,
} from 'lucide-react';
import type { LiveTransController } from '../hooks/useLiveTrans';
import { LANGUAGES } from '../services/languages';
import { AudioSourcePicker } from './AudioSourcePicker';
import { Meter } from './Meter';
import { ProviderModelSelector } from './ProviderModelSelector';

interface Props {
  controller: LiveTransController;
}

export function TopControlBar({ controller }: Props) {
  const settings = controller.settings!;
  const phase = controller.session.phase;
  const running = phase === 'running';
  const stopping = phase === 'stopping';
  const busy = controller.busy;
  const overlayActive = controller.overlayVisible;
  const ttsEnabled = settings.tts.enabled;

  return (
    <header className="topbar">
      <div className="brand">
        <span className="brand-mark">
          <AudioLines size={20} strokeWidth={1.5} />
        </span>
        <span className="brand-text">
          <span className="brand-name">LIVE TRANS</span>
          <span className="brand-sub">REALTIME SPEECH PIPELINE</span>
        </span>
      </div>

      <AudioSourcePicker controller={controller} />

      <div className="lang-pair">
        <div className="lang-select">
          <span className="field-caption">SOURCE</span>
          <div className="select-shell">
            <select
              aria-label="Source language"
              value={settings.translation.sourceLanguage}
              onChange={(event) => void controller.setSourceLanguage(event.target.value)}
              disabled={busy}
            >
              {LANGUAGES.map((language) => (
                <option key={language.code} value={language.code}>
                  {language.name}
                </option>
              ))}
            </select>
            <ChevronDown size={13} strokeWidth={1.5} className="chevron" />
          </div>
        </div>
        <ArrowRight size={15} strokeWidth={1.5} className="lang-arrow" />
        <div className="lang-select">
          <span className="field-caption">TARGET</span>
          <div className="select-shell target-select">
            <select
              aria-label="Target language"
              value={settings.translation.targetLanguage}
              onChange={(event) => controller.setTargetLanguage(event.target.value)}
              disabled={busy}
            >
              {LANGUAGES.map((language) => (
                <option key={language.code} value={language.code}>
                  {language.name}
                </option>
              ))}
            </select>
            <ChevronDown size={13} strokeWidth={1.5} className="chevron" />
          </div>
        </div>
      </div>

      <ProviderModelSelector controller={controller} />

      <div className="topbar-spacer" />

      <div className="transport">
        <Meter rms={controller.metrics.rms} peak={controller.metrics.peak} />
        {running || stopping ? (
          <button
            type="button"
            className="btn btn-stop"
            onClick={() => void controller.stopSession()}
            disabled={busy || stopping}
          >
            {stopping ? (
              <Loader2 size={15} strokeWidth={1.5} className="spin" />
            ) : (
              <Square size={14} strokeWidth={1.5} />
            )}
            {stopping ? 'Stopping' : 'Stop'}
          </button>
        ) : (
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void controller.startSession()}
            disabled={busy}
          >
            {phase === 'loading' || busy ? (
              <Loader2 size={15} strokeWidth={1.5} className="spin" />
            ) : (
              <Play size={15} strokeWidth={1.5} />
            )}
            {phase === 'loading' ? 'Starting' : 'Start'}
          </button>
        )}
      </div>

      <div className="topbar-toggles">
        <button
          type="button"
          className={`toggle-btn ${overlayActive ? 'active' : ''}`}
          onClick={() => void controller.toggleOverlay()}
          title={`Toggle overlay (${controller.hotkeys.toggleOverlay})`}
          aria-pressed={overlayActive}
        >
          <Layers size={15} strokeWidth={1.5} />
          <span>Overlay</span>
        </button>
        <button
          type="button"
          className={`toggle-btn ${ttsEnabled ? 'active' : ''} ${
            controller.ttsSpeaking ? 'speaking' : ''
          }`}
          onClick={() => void controller.setTtsEnabled(!ttsEnabled)}
          title="Toggle text-to-speech for translated text"
          aria-pressed={ttsEnabled}
        >
          {ttsEnabled ? (
            <Volume2 size={15} strokeWidth={1.5} />
          ) : (
            <VolumeX size={15} strokeWidth={1.5} />
          )}
          <span>TTS</span>
          {controller.ttsSpeaking && <span className="speaking-dot" />}
        </button>
        <button
          type="button"
          className="icon-btn"
          onClick={() => controller.setInspectorOpen(!controller.inspectorOpen)}
          title="Toggle inspector"
          aria-pressed={controller.inspectorOpen}
        >
          <SlidersHorizontal size={16} strokeWidth={1.5} />
        </button>
        <button
          type="button"
          className="icon-btn"
          onClick={() => controller.toggleTheme()}
          title={settings.theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
        >
          {settings.theme === 'dark' ? (
            <Sun size={16} strokeWidth={1.5} />
          ) : (
            <Moon size={16} strokeWidth={1.5} />
          )}
        </button>
      </div>
    </header>
  );
}
