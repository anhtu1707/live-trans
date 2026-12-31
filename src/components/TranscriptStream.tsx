import { useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertCircle,
  AlertTriangle,
  ArrowDownToLine,
  Check,
  ChevronDown,
  Copy,
  Download,
  Loader2,
  Pin,
  PinOff,
  Radio,
  RefreshCw,
  Trash2,
  Volume2,
} from 'lucide-react';
import type { LiveTransController } from '../hooks/useLiveTrans';
import { copyText, formatClock } from '../services/format';
import type { Draft, Segment } from '../types';

interface Props {
  controller: LiveTransController;
}

interface SegmentRowProps {
  segment: Segment;
  pinned: boolean;
  copied: boolean;
  targetLanguage: string;
  onCopy: (segment: Segment) => void;
  onSpeak: (segment: Segment) => void;
  onPin: (id: number) => void;
}

function translationStatusLabel(status: string): string {
  switch (status) {
    case 'pending':
      return 'QUEUED';
    case 'streaming':
      return 'STREAMING';
    case 'done':
      return 'FINAL';
    case 'error':
      return 'ERROR';
    default:
      return status.toUpperCase();
  }
}

function SegmentRow({
  segment,
  pinned,
  copied,
  targetLanguage,
  onCopy,
  onSpeak,
  onPin,
}: SegmentRowProps) {
  const hasTarget = segment.translation.trim().length > 0;
  const status = segment.translationStatus;
  const sourceText = segment.source;
  return (
    <article className={`segment-row status-${status}`} id={`segment-${segment.id}`}>
      <div className="segment-meta">
        <span className="segment-time mono">{formatClock(segment.start)}</span>
        <span className="segment-tag">FINAL</span>
        {segment.latencyMs !== null && (
          <span className="segment-latency mono">{segment.latencyMs} ms</span>
        )}
      </div>
      <div className="segment-columns">
        <div className="source-col">
          <p className="source-text">{sourceText}</p>
        </div>
        <div className="target-col">
          {(status === 'pending' || (status === 'streaming' && !hasTarget)) && (
            <div className="translation-pending">
              <span className="skeleton-line" />
              <span className="pending-label">
                {status === 'pending' ? 'Queued for translation' : 'Translating'}
              </span>
            </div>
          )}
          {status === 'error' && (
            <div className="translation-error">
              <AlertCircle size={15} strokeWidth={1.5} />
              <span>{segment.error ?? 'Translation failed'}</span>
            </div>
          )}
          {hasTarget && status !== 'error' && (
            <p className={`target-text ${status === 'streaming' ? 'streaming' : ''}`}>
              {segment.translation}
              {status === 'streaming' && <span className="stream-caret" />}
            </p>
          )}
          {status === 'done' && segment.provider && (
            <div className="translation-foot" title={segment.model ?? ''}>
              <span className="translation-status-dot" />
              {status.toUpperCase()}
              {segment.provider ? `  |  ${segment.provider}` : ''}
              {segment.model ? `  |  ${segment.model}` : ''}
            </div>
          )}
        </div>
      </div>
      <div className="segment-actions">
        <button
          type="button"
          className="icon-btn small"
          title="Copy translation"
          onClick={() => onCopy(segment)}
          disabled={!hasTarget && !sourceText.trim()}
        >
          {copied ? <Check size={14} strokeWidth={1.5} /> : <Copy size={14} strokeWidth={1.5} />}
        </button>
        <button
          type="button"
          className="icon-btn small"
          title="Speak translation again"
          onClick={() => onSpeak(segment)}
          disabled={!hasTarget && !sourceText.trim()}
        >
          <Volume2 size={14} strokeWidth={1.5} />
        </button>
        <button
          type="button"
          className={`icon-btn small ${pinned ? 'active' : ''}`}
          title={pinned ? 'Unpin segment' : 'Pin segment'}
          onClick={() => onPin(segment.id)}
          aria-pressed={pinned}
        >
          {pinned ? (
            <PinOff size={14} strokeWidth={1.5} />
          ) : (
            <Pin size={14} strokeWidth={1.5} />
          )}
        </button>
      </div>
    </article>
  );
}

function DraftRow({ draft, targetLanguage }: { draft: Draft; targetLanguage: string }) {
  const status = draft.translationStatus;
  const hasTranslation = draft.translation.trim().length > 0;
  return (
    <article className="segment-row draft-row" aria-live="polite">
      <div className="segment-meta">
        <span className="segment-time mono">DRAFT</span>
        <span className="segment-tag draft-tag">LIVE</span>
        <span className="draft-pulse" />
      </div>
      <div className="segment-columns">
        <div className="source-col">
          <p className="source-text draft-source">{draft.text}</p>
        </div>
        <div className="target-col">
          {status === 'disabled' && (
            <p className="draft-status muted">Partial translation preview is off.</p>
          )}
          {status === 'debouncing' && !hasTranslation && (
            <p className="draft-status muted">
              <Loader2 size={13} strokeWidth={1.5} className="spin" /> Waiting for a pause
            </p>
          )}
          {status === 'debouncing' && hasTranslation && (
            <p className="target-text draft-target faded">{draft.translation}</p>
          )}
          {status === 'streaming' && (
            <p className="target-text draft-target">
              {hasTranslation ? draft.translation : 'Translating'}
              <span className="stream-caret" />
            </p>
          )}
          {status === 'done' && (
            <p className="target-text draft-target">{draft.translation || draft.text}</p>
          )}
          {status === 'error' && (
            <div className="translation-error">
              <AlertCircle size={15} strokeWidth={1.5} />
              <span>{draft.error ?? 'Partial translation failed'}</span>
            </div>
          )}
          <div className="translation-foot draft-foot">
            Target {targetLanguage.toUpperCase()}  |  {status === 'done' ? 'preview' : status}
          </div>
        </div>
      </div>
      <div className="segment-actions" />
    </article>
  );
}

export function TranscriptStream({ controller }: Props) {
  const { transcript, session, settings } = controller;
  const [pinnedIds, setPinnedIds] = useState<Set<number>>(new Set());
  const [autoScroll, setAutoScroll] = useState(true);
  const [exportOpen, setExportOpen] = useState(false);
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const exportRef = useRef<HTMLDivElement>(null);
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const targetLanguage = settings!.translation.targetLanguage;
  const phase = session.phase;

  useEffect(() => {
    if (transcript.segments.length === 0) {
      setPinnedIds(new Set());
    }
  }, [transcript.segments.length]);

  useEffect(() => {
    if (phase === 'loading') setPinnedIds(new Set());
  }, [phase]);

  useEffect(() => {
    if (!autoScroll) return;
    const el = scrollRef.current;
    if (!el) return;
    el.scrollTop = el.scrollHeight;
  }, [autoScroll, transcript.segments.length, transcript.draft?.text, transcript.draft?.translation]);

  useEffect(() => {
    if (!exportOpen) return;
    const onPointerDown = (event: MouseEvent) => {
      if (exportRef.current && !exportRef.current.contains(event.target as Node)) {
        setExportOpen(false);
      }
    };
    document.addEventListener('mousedown', onPointerDown);
    return () => document.removeEventListener('mousedown', onPointerDown);
  }, [exportOpen]);

  useEffect(
    () => () => {
      if (copyTimerRef.current !== null) clearTimeout(copyTimerRef.current);
    },
    [],
  );

  const pinnedSegments = useMemo(
    () => transcript.segments.filter((segment) => pinnedIds.has(segment.id)),
    [transcript.segments, pinnedIds],
  );

  const togglePin = (id: number) => {
    setPinnedIds((previous) => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleCopy = async (segment: Segment) => {
    const text = segment.translation.trim() || segment.source.trim();
    const ok = await copyText(text);
    if (!ok) {
      controller.addToast('error', 'Clipboard copy failed.');
      return;
    }
    setCopiedId(segment.id);
    if (copyTimerRef.current !== null) clearTimeout(copyTimerRef.current);
    copyTimerRef.current = setTimeout(() => setCopiedId(null), 1400);
  };

  const handleSpeak = (segment: Segment) => {
    const text = segment.translation.trim() || segment.source.trim();
    if (text) void controller.speakAgain(text, targetLanguage);
  };

  const handleExport = (format: string) => {
    setExportOpen(false);
    void controller.exportTranscript(format);
  };

  const segmentCount = transcript.segments.length;
  const translatedCount = transcript.segments.filter((s) => s.translationStatus === 'done').length;

  return (
    <section className="stream-pane">
      <div className="stream-toolbar">
        <div className="stream-heading">
          <span className="stream-title">
            <Radio size={15} strokeWidth={1.5} />
            TRANSCRIPT STREAM
          </span>
          <span className="stream-counts mono">
            {segmentCount} segments  |  {translatedCount} translated
          </span>
        </div>
        <div className="stream-tools">
          <button
            type="button"
            className={`tool-btn ${autoScroll ? 'active' : ''}`}
            onClick={() => setAutoScroll((value) => !value)}
            title="Follow new segments automatically"
            aria-pressed={autoScroll}
          >
            <ArrowDownToLine size={14} strokeWidth={1.5} />
            <span>Follow</span>
          </button>
          <button
            type="button"
            className="tool-btn"
            onClick={() => void controller.clearTranscript()}
            title="Clear transcript"
            disabled={segmentCount === 0 && !transcript.draft}
          >
            <Trash2 size={14} strokeWidth={1.5} />
            <span>Clear</span>
          </button>
          <div className="export-wrap" ref={exportRef}>
            <button
              type="button"
              className={`tool-btn ${exportOpen ? 'active' : ''}`}
              onClick={() => setExportOpen((value) => !value)}
              title="Export transcript"
              disabled={segmentCount === 0}
            >
              <Download size={14} strokeWidth={1.5} />
              <span>Export</span>
              <ChevronDown size={12} strokeWidth={1.5} />
            </button>
            {exportOpen && (
              <div className="popover export-menu">
                <button type="button" onClick={() => handleExport('srt')}>
                  <span className="export-format">SRT</span>
                  <span className="export-desc">Subtitle file with timestamps</span>
                </button>
                <button type="button" onClick={() => handleExport('txt')}>
                  <span className="export-format">TXT</span>
                  <span className="export-desc">Bilingual source and translation</span>
                </button>
                <button type="button" onClick={() => handleExport('json')}>
                  <span className="export-format">JSON</span>
                  <span className="export-desc">Full segment metadata</span>
                </button>
              </div>
            )}
          </div>
        </div>
      </div>

      {session.audioWarning && (
        <div className="stream-banner warning">
          <AlertTriangle size={14} strokeWidth={1.5} />
          <span>{session.audioWarning}</span>
        </div>
      )}
      {phase === 'error' && session.error && (
        <div className="stream-banner error">
          <AlertCircle size={14} strokeWidth={1.5} />
          <span>{session.error}</span>
          <button
            type="button"
            className="btn btn-small"
            onClick={() => void controller.startSession()}
            disabled={controller.busy}
          >
            <RefreshCw size={13} strokeWidth={1.5} />
            Retry start
          </button>
        </div>
      )}

      {pinnedSegments.length > 0 && (
        <div className="pinned-strip">
          <div className="pinned-heading">
            <Pin size={13} strokeWidth={1.5} />
            PINNED
          </div>
          <div className="pinned-list">
            {pinnedSegments.map((segment) => (
              <div key={segment.id} className="pinned-item">
                <span className="pinned-time mono">{formatClock(segment.start)}</span>
                <span className="pinned-text">
                  {segment.translation.trim() || segment.source}
                </span>
                <button
                  type="button"
                  className="icon-btn tiny"
                  onClick={() => togglePin(segment.id)}
                  title="Unpin"
                  aria-label="Unpin segment"
                >
                  <PinOff size={12} strokeWidth={1.5} />
                </button>
              </div>
            ))}
          </div>
        </div>
      )}

      <div className="stream-columns-header">
        <span className="header-rail">TIME</span>
        <div className="header-columns">
          <span>SOURCE TRANSCRIPT</span>
          <span>TRANSLATED OUTPUT</span>
        </div>
        <span className="header-actions" />
      </div>

      <div className="stream-scroll" ref={scrollRef}>
        <div className="stream-inner">
          {segmentCount === 0 && !transcript.draft && phase === 'running' && (
            <div className="stream-empty listening">
              <div className="listening-bars" aria-hidden="true">
                <span />
                <span />
                <span />
                <span />
                <span />
                <span />
                <span />
              </div>
              <h2>Listening to {session.sourceLabel ?? 'audio input'}</h2>
              <p>
                Speak or play audio. Draft text appears here as it is recognized; finalized
                sentences are translated immediately.
              </p>
              <div className="empty-hint">
                <span className="hint-label">LANGUAGE PAIR</span>
                <span className="mono">
                  {settings!.translation.sourceLanguage.toUpperCase()} to{' '}
                  {settings!.translation.targetLanguage.toUpperCase()}
                </span>
              </div>
            </div>
          )}

          {segmentCount === 0 && !transcript.draft && phase === 'loading' && (
            <div className="stream-empty">
              <Loader2 size={22} strokeWidth={1.5} className="spin" />
              <h2>Loading speech recognition</h2>
              <p>
                Loading TinyASR models and opening the selected audio capture source. This can take
                a few seconds on first run.
              </p>
            </div>
          )}

          {segmentCount === 0 && !transcript.draft && phase !== 'running' && phase !== 'loading' && (
            <div className="stream-empty onboarding">
              <span className="empty-kicker">READY</span>
              <h2>Realtime transcription and translation</h2>
              <p className="empty-lead">
                Select your audio input and language pair above, choose a translation model, then
                start the session. TinyASR runs offline on CPU; translation streams from the selected
                provider.
              </p>
              <div className="setup-steps">
                <div className="setup-step">
                  <span className="step-index mono">01</span>
                  <div>
                    <strong>Choose audio source</strong>
                    <p>Microphone, a playing application's process tree, or system audio.</p>
                  </div>
                </div>
                <div className="setup-step">
                  <span className="step-index mono">02</span>
                  <div>
                    <strong>Configure language and model</strong>
                    <p>Set source and target languages, then fetch and select a provider model.</p>
                  </div>
                </div>
                <div className="setup-step">
                  <span className="step-index mono">03</span>
                  <div>
                    <strong>Start and review</strong>
                    <p>Draft text updates live. Final segments can be pinned, replayed, or exported.</p>
                  </div>
                </div>
              </div>
            </div>
          )}

          {transcript.segments.map((segment) => (
            <SegmentRow
              key={segment.id}
              segment={segment}
              pinned={pinnedIds.has(segment.id)}
              copied={copiedId === segment.id}
              targetLanguage={targetLanguage}
              onCopy={(item) => void handleCopy(item)}
              onSpeak={handleSpeak}
              onPin={togglePin}
            />
          ))}

          {transcript.draft && (
            <DraftRow draft={transcript.draft} targetLanguage={targetLanguage} />
          )}
        </div>
      </div>
    </section>
  );
}
