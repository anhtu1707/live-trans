import type { LiveTransController } from '../hooks/useLiveTrans';
import { formatElapsed } from '../services/format';

interface Props {
  controller: LiveTransController;
}

export function StatusBar({ controller }: Props) {
  const { session, metrics, settings, currentProviderInfo } = controller;
  const phase = session.phase;
  const model = settings!.translation.providers[settings!.translation.provider]?.model;
  const warnings = session.warnings.length;
  return (
    <footer className="statusbar">
      <div className="status-left">
        <span className={`phase-chip phase-${phase}`}>
          <span className="phase-dot" />
          {phase === 'running'
            ? 'LIVE'
            : phase === 'loading'
              ? 'STARTING'
              : phase === 'stopping'
                ? 'STOPPING'
                : phase === 'error'
                  ? 'ERROR'
                  : 'IDLE'}
        </span>
        {session.sourceLabel && <span className="status-item">{session.sourceLabel}</span>}
        <span className="status-item mono">
          {settings!.translation.sourceLanguage.toUpperCase()} to{' '}
          {settings!.translation.targetLanguage.toUpperCase()}
        </span>
        <span className="status-item status-provider" title={currentProviderInfo?.description}>
          {currentProviderInfo?.name ?? settings!.translation.provider}
          {model ? ` / ${model}` : ' / no model'}
        </span>
        {warnings > 0 && (
          <span className="status-item warning-text" title={session.warnings.join('\n')}>
            {warnings} warning{warnings > 1 ? 's' : ''}
          </span>
        )}
        {session.error && (
          <span className="status-item danger-text" title={session.error}>
            {session.error}
          </span>
        )}
      </div>
      <div className="status-right">
        <span className="status-metric mono" title="Live Trans process CPU usage">
          CPU {metrics.cpuPercent.toFixed(0)}%
        </span>
        <span className="status-metric mono" title="Live Trans process memory">
          RAM {metrics.memoryMb.toFixed(0)} MB
        </span>
        <span className="status-metric mono" title="Last speech recognition chunk latency">
          STT {metrics.sttLatencyMs} ms
        </span>
        <span className="status-metric mono" title="Last translation latency">
          MT {metrics.mtLatencyMs} ms
        </span>
        <span className="status-metric mono" title="TTS pending queue depth">
          TTS {metrics.ttsQueueDepth}
          {metrics.ttsSpeaking ? ' ON' : ''}
          {metrics.ttsDropped > 0 ? ` / ${metrics.ttsDropped} dropped` : ''}
        </span>
        <span className="status-metric mono" title="Session elapsed time">
          {formatElapsed(metrics.sessionElapsedSecs)}
        </span>
      </div>
    </footer>
  );
}
