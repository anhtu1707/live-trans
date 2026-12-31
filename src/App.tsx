import { useEffect } from 'react';
import { AlertCircle, AudioLines, Loader2, RefreshCw } from 'lucide-react';
import { SettingsPanel } from './components/SettingsPanel';
import { StatusBar } from './components/StatusBar';
import { ToastStack } from './components/ToastStack';
import { TopControlBar } from './components/TopControlBar';
import { TranscriptStream } from './components/TranscriptStream';
import { useLiveTrans } from './hooks/useLiveTrans';

export default function App() {
  const controller = useLiveTrans();

  useEffect(() => {
    document.title =
      controller.session.phase === 'running' ? 'Live Trans - Live' : 'Live Trans';
  }, [controller.session.phase]);

  if (!controller.loaded || !controller.settings) {
    return (
      <div className="boot-screen">
        <div className="boot-card">
          <span className="boot-mark">
            <AudioLines size={26} strokeWidth={1.5} />
          </span>
          <span className="boot-kicker">LIVE TRANS</span>
          {controller.initError ? (
            <>
              <h1>Application could not initialize</h1>
              <div className="boot-error">
                <AlertCircle size={16} strokeWidth={1.5} />
                <span>{controller.initError}</span>
              </div>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => window.location.reload()}
              >
                <RefreshCw size={15} strokeWidth={1.5} />
                Retry
              </button>
            </>
          ) : (
            <>
              <h1>Starting workspace</h1>
              <p>
                <Loader2 size={14} strokeWidth={1.5} className="spin" />
                Loading settings, audio devices, and pipeline state
              </p>
            </>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="app-shell">
      <TopControlBar controller={controller} />
      <div className={`workspace ${controller.inspectorOpen ? 'inspector-open' : ''}`}>
        <main className="main-pane">
          <TranscriptStream controller={controller} />
        </main>
        {controller.inspectorOpen && <SettingsPanel controller={controller} />}
      </div>
      <StatusBar controller={controller} />
      <ToastStack toasts={controller.toasts} onDismiss={controller.dismissToast} />
    </div>
  );
}
