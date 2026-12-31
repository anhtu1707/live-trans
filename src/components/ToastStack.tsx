import { useMemo } from 'react';
import { AlertTriangle, CheckCircle2, Info, X, XCircle } from 'lucide-react';
import type { ToastItem } from '../types';

interface Props {
  toasts: ToastItem[];
  onDismiss: (id: number) => void;
}

function toastIcon(level: string) {
  if (level === 'error') return <XCircle size={16} strokeWidth={1.5} />;
  if (level === 'warning') return <AlertTriangle size={16} strokeWidth={1.5} />;
  if (level === 'success') return <CheckCircle2 size={16} strokeWidth={1.5} />;
  return <Info size={16} strokeWidth={1.5} />;
}

export function ToastStack({ toasts, onDismiss }: Props) {
  const visible = useMemo(() => toasts.slice(-4), [toasts]);
  return (
    <div className="toast-stack" aria-live="polite">
      {visible.map((toast) => (
        <div key={toast.id} className={`toast toast-${toast.level}`}>
          <span className="toast-icon">{toastIcon(toast.level)}</span>
          <span className="toast-message">{toast.message}</span>
          <button
            type="button"
            className="toast-close"
            onClick={() => onDismiss(toast.id)}
            aria-label="Dismiss notification"
          >
            <X size={14} strokeWidth={1.5} />
          </button>
        </div>
      ))}
    </div>
  );
}
