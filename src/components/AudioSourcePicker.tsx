import { useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  AppWindow,
  Check,
  ChevronDown,
  Mic,
  MonitorSpeaker,
  RefreshCw,
  Volume2,
} from 'lucide-react';
import type { LiveTransController } from '../hooks/useLiveTrans';
import type { AudioSource, AudioSourceInfo } from '../types';

interface Props {
  controller: LiveTransController;
}

type Tab = 'mic' | 'app' | 'system';

function sourceIcon(source: AudioSource | null) {
  if (!source || source.kind === 'mic') return <Mic size={15} strokeWidth={1.5} />;
  if (source.kind === 'app') return <AppWindow size={15} strokeWidth={1.5} />;
  return <Volume2 size={15} strokeWidth={1.5} />;
}

function currentSourceLabel(source: AudioSource | null): string {
  if (!source) return 'Audio source';
  if (source.kind === 'mic') return source.deviceId ? source.name : 'Default microphone';
  if (source.kind === 'app') return source.name;
  return 'System audio';
}

export function AudioSourcePicker({ controller }: Props) {
  const [open, setOpen] = useState(false);
  const [tab, setTab] = useState<Tab>('mic');
  const wrapRef = useRef<HTMLDivElement>(null);
  const settings = controller.settings;
  const sources = controller.sources;
  const source = settings?.audio.source ?? null;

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

  const choose = async (next: AudioSource) => {
    setOpen(false);
    await controller.setAudioSource(next);
  };

  const mics = sources?.microphones ?? [];
  const apps = sources?.applications ?? [];
  const system = sources?.system ?? null;

  const micItem = (info: AudioSourceInfo, label: string) => {
    const deviceId = info.id === 'mic:default' ? '' : info.id.slice(4);
    const active =
      source?.kind === 'mic' && source.deviceId === deviceId;
    return (
      <button
        key={info.id}
        type="button"
        className={`picker-item ${active ? 'selected' : ''}`}
        onClick={() => void choose({ kind: 'mic', deviceId, name: label })}
      >
        <span className="picker-item-icon"><Mic size={15} strokeWidth={1.5} /></span>
        <span className="picker-item-text">
          <span className="picker-item-name">{label}</span>
          <span className="picker-item-detail">{info.detail ?? 'Input device'}</span>
        </span>
        {active && <Check size={15} strokeWidth={1.5} className="picker-check" />}
      </button>
    );
  };

  const appItem = (info: AudioSourceInfo) => {
    const active =
      source?.kind === 'app' && source.processId === info.processId;
    return (
      <button
        key={info.id}
        type="button"
        className={`picker-item ${active ? 'selected' : ''}`}
        disabled={sources?.perAppSupported === false}
        title={
          sources?.perAppSupported === false
            ? 'Per-application capture requires Windows 11 build 20348 or newer. Use System audio instead.'
            : `Capture audio from ${info.name}`
        }
        onClick={() =>
          void choose({
            kind: 'app',
            processId: info.processId ?? 0,
            name: info.name,
          })
        }
      >
        <span className="picker-item-icon"><AppWindow size={15} strokeWidth={1.5} /></span>
        <span className="picker-item-text">
          <span className="picker-item-name">
            {info.name}
            {info.activeAudio && <span className="active-dot" title="Playing audio" />}
          </span>
          <span className="picker-item-detail">{info.detail ?? 'Application audio session'}</span>
        </span>
        {active && <Check size={15} strokeWidth={1.5} className="picker-check" />}
      </button>
    );
  };

  return (
    <div className="picker-wrap" ref={wrapRef}>
      <button
        type="button"
        className={`source-trigger ${open ? 'open' : ''}`}
        onClick={() => setOpen((value) => !value)}
        disabled={controller.busy}
        title="Select audio source"
      >
        <span className={`source-kind source-kind-${source?.kind ?? 'mic'}`}>
          {sourceIcon(source)}
        </span>
        <span className="source-trigger-text">
          <span className="source-trigger-kicker">AUDIO SOURCE</span>
          <span className="source-trigger-label">{currentSourceLabel(source)}</span>
        </span>
        <ChevronDown size={14} strokeWidth={1.5} className="chevron" />
      </button>
      {open && (
        <div className="popover source-popover" role="dialog" aria-label="Audio source picker">
          <div className="popover-header">
            <span className="popover-title">Audio source</span>
            <button
              type="button"
              className="icon-btn small"
              title="Refresh audio sources"
              onClick={() => void controller.refreshSources()}
              disabled={controller.sourcesLoading}
            >
              <RefreshCw
                size={14}
                strokeWidth={1.5}
                className={controller.sourcesLoading ? 'spin' : ''}
              />
            </button>
          </div>
          <div className="picker-tabs" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'mic'}
              className={tab === 'mic' ? 'active' : ''}
              onClick={() => setTab('mic')}
            >
              <Mic size={14} strokeWidth={1.5} /> Microphone
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'app'}
              className={tab === 'app' ? 'active' : ''}
              onClick={() => setTab('app')}
            >
              <AppWindow size={14} strokeWidth={1.5} /> Applications
              {apps.length > 0 && <span className="tab-count">{apps.length}</span>}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'system'}
              className={tab === 'system' ? 'active' : ''}
              onClick={() => setTab('system')}
            >
              <MonitorSpeaker size={14} strokeWidth={1.5} /> System
            </button>
          </div>
          <div className="picker-list">
            {tab === 'mic' && (
              <>
                {micItem(
                  mics[0] ?? {
                    id: 'mic:default',
                    kind: 'mic',
                    name: 'Default microphone',
                    detail: 'Follow system default input',
                    processId: null,
                    isDefault: true,
                    activeAudio: null,
                  },
                  'Default microphone',
                )}
                {mics.slice(1).map((info) => micItem(info, info.name))}
              </>
            )}
            {tab === 'app' && (
              <>
                {sources?.perAppSupported === false && (
                  <div className="picker-note warning-note">
                    <AlertTriangle size={13} strokeWidth={1.5} />
                    <span>{sources.perAppNote}</span>
                  </div>
                )}
                {apps.length === 0 && (
                  <div className="picker-empty">
                    <p>No applications are currently playing audio.</p>
                    <p className="muted">
                      Start playback in an app, then press refresh. Application capture follows the
                      full process tree on Windows and PulseAudio/PipeWire streams on Linux.
                    </p>
                  </div>
                )}
                {apps.map(appItem)}
              </>
            )}
            {tab === 'system' && (
              <>
                {system ? (
                  <button
                    type="button"
                    className={`picker-item ${
                      source?.kind === 'system' ? 'selected' : ''
                    }`}
                    onClick={() => void choose({ kind: 'system' })}
                  >
                    <span className="picker-item-icon">
                      <MonitorSpeaker size={15} strokeWidth={1.5} />
                    </span>
                    <span className="picker-item-text">
                      <span className="picker-item-name">{system.name}</span>
                      <span className="picker-item-detail">{system.detail}</span>
                    </span>
                    {source?.kind === 'system' && (
                      <Check size={15} strokeWidth={1.5} className="picker-check" />
                    )}
                  </button>
                ) : (
                  <div className="picker-empty">
                    <p>System audio loopback is not available on this platform.</p>
                  </div>
                )}
                {settings?.audio.appFallbackSystem && (
                  <div className="picker-note">
                    Application capture falls back to system audio if the selected process is
                    unavailable.
                  </div>
                )}
              </>
            )}
          </div>
          {sources?.warning && (
            <div className="picker-warning">
              <AlertTriangle size={13} strokeWidth={1.5} /> {sources.warning}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
