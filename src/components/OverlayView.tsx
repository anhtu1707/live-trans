import { useCallback, useEffect, useRef, useState } from 'react';
import { GripVertical, Lock, LockOpen } from 'lucide-react';
import { api, onEvent } from '../services/api';
import {
  applyTranscriptEvents,
  emptyTranscript,
  fromSnapshot,
  type TranscriptState,
} from '../services/transcript';
import type { OverlayConfig, TranscriptEvent } from '../types';

interface OverlayEntry {
  key: string;
  source: string;
  target: string;
  draft: boolean;
  status: string;
}

function buildEntries(transcript: TranscriptState, config: OverlayConfig): OverlayEntry[] {
  const entries: OverlayEntry[] = transcript.segments.map((segment) => {
    const translation = segment.translation.trim();
    const pending = segment.translationStatus === 'pending' || segment.translationStatus === 'streaming';
    const target = translation || (pending ? 'Translating...' : segment.source);
    return {
      key: `s-${segment.id}`,
      source: segment.source,
      target,
      draft: false,
      status: segment.translationStatus,
    };
  });
  if (transcript.draft) {
    const draft = transcript.draft;
    const translation = draft.translation.trim();
    const waiting = draft.translationStatus === 'debouncing' || draft.translationStatus === 'streaming';
    const target = translation || (waiting ? 'Translating...' : draft.text);
    entries.push({
      key: `d-${draft.revision}`,
      source: draft.text,
      target,
      draft: true,
      status: draft.translationStatus,
    });
  }
  return entries.slice(-config.lines);
}

export function OverlayView() {
  const [config, setConfig] = useState<OverlayConfig | null>(null);
  const [transcript, setTranscript] = useState<TranscriptState>(emptyTranscript);
  const pendingRef = useRef<TranscriptEvent[]>([]);
  const rafRef = useRef<number | null>(null);

  const flush = useCallback(() => {
    rafRef.current = null;
    const events = pendingRef.current;
    pendingRef.current = [];
    if (events.length > 0) {
      setTranscript((previous) => applyTranscriptEvents(previous, events));
    }
  }, []);

  const enqueue = useCallback(
    (event: TranscriptEvent) => {
      pendingRef.current.push(event);
      if (rafRef.current === null) {
        rafRef.current = requestAnimationFrame(flush);
      }
    },
    [flush],
  );

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    const setup = async () => {
      const registrations: Array<Promise<() => void>> = [
        onEvent<OverlayConfig>('overlay-config', (next) => {
          if (!disposed) setConfig(next);
        }),
        onEvent<TranscriptEvent>('transcript-event', (event) => {
          if (!disposed) enqueue(event);
        }),
      ];
      const results = await Promise.allSettled(registrations);
      for (const result of results) {
        if (result.status === 'fulfilled') {
          if (disposed) result.value();
          else unlisteners.push(result.value);
        }
      }
      if (disposed) return;
      try {
        const payload = await api.overlayState();
        if (disposed) return;
        setConfig(payload.config);
        setTranscript(fromSnapshot(payload.transcript));
      } catch {
        // Main process may still be starting; events will provide config.
      }
    };
    void setup();
    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
    };
  }, [enqueue]);

  if (!config) {
    return <div className="overlay-root" />;
  }

  const entries = buildEntries(transcript, config);
  const opacity = Math.min(1, Math.max(0, config.backgroundOpacity));

  const onDragStart = (event: React.MouseEvent<HTMLDivElement>) => {
    if (config.locked) return;
    const target = event.target as HTMLElement;
    if (target.closest('button')) return;
    if (event.button !== 0) return;
    event.preventDefault();
    void api.overlayStartDrag().catch(() => undefined);
  };

  const toggleLock = async () => {
    try {
      const updated = await api.overlayUpdateConfig({ ...config, locked: !config.locked });
      setConfig(updated);
    } catch {
      // Ignore transient update errors in overlay.
    }
  };

  return (
    <div className="overlay-root">
      <div
        className="overlay-panel"
        style={{
          backgroundColor: `rgba(10, 11, 13, ${opacity})`,
          backdropFilter: opacity > 0.02 ? 'blur(10px) saturate(115%)' : 'none',
          WebkitBackdropFilter: opacity > 0.02 ? 'blur(10px) saturate(115%)' : 'none',
          ['--overlay-font' as string]: `${config.fontSize}px`,
        }}
      >
        <div
          className={`overlay-header ${config.locked ? 'locked' : 'draggable'}`}
          onMouseDown={onDragStart}
        >
          <span className="overlay-grip">
            {config.locked ? (
              <Lock size={13} strokeWidth={1.5} />
            ) : (
              <GripVertical size={14} strokeWidth={1.5} />
            )}
          </span>
          <span className="overlay-title">
            LIVE TRANS
            {entries.some((entry) => entry.draft) && <span className="overlay-live-dot" />}
          </span>
          <span className="overlay-header-spacer" />
          {config.clickThrough && <span className="overlay-badge">CLICK-THROUGH</span>}
          {config.locked && <span className="overlay-badge">LOCKED</span>}
          <button
            type="button"
            className="overlay-btn"
            onMouseDown={(event) => event.stopPropagation()}
            onClick={() => void toggleLock()}
            title={config.locked ? 'Unlock overlay position' : 'Lock overlay position'}
            aria-label={config.locked ? 'Unlock overlay position' : 'Lock overlay position'}
          >
            {config.locked ? (
              <Lock size={13} strokeWidth={1.5} />
            ) : (
              <LockOpen size={13} strokeWidth={1.5} />
            )}
          </button>
        </div>

        <div className={`overlay-content mode-${config.mode}`}>
          {entries.length === 0 ? (
            <div className="overlay-empty">
              No transcript yet. Start a session in the main window.
            </div>
          ) : (
            entries.map((entry) => (
              <div
                key={entry.key}
                className={`overlay-entry ${entry.draft ? 'draft' : 'final'} status-${entry.status}`}
              >
                {config.mode !== 'translation' && (
                  <div className="overlay-line overlay-source-line">{entry.source}</div>
                )}
                {config.mode !== 'source' && (
                  <div className="overlay-line overlay-target-line">{entry.target}</div>
                )}
              </div>
            ))
          )}
        </div>

        {!config.locked && !config.clickThrough && (
          <div className="overlay-hint">
            Drag header to move  |  Ctrl+Alt+Shift+C toggles click-through
          </div>
        )}
      </div>
    </div>
  );
}
