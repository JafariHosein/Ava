import { AlertCircle, CheckCircle, Info, X } from "lucide-react";

export interface ToastItem {
  id: number;
  tone: "success" | "error" | "info";
  title: string;
  detail?: string;
}

interface ToastsProps {
  toasts: ToastItem[];
  onDismiss: (id: number) => void;
}

export function Toasts({ toasts, onDismiss }: ToastsProps) {
  return (
    <div className="toasts" aria-live="polite" aria-atomic="false">
      {toasts.map((toast) => {
        const Icon =
          toast.tone === "success" ? CheckCircle : toast.tone === "error" ? AlertCircle : Info;
        return (
          <div className={`toast toast-${toast.tone}`} role="status" key={toast.id}>
            <span className="toast-icon">
              <Icon size={18} strokeWidth={2} />
            </span>
            <div className="toast-body">
              <strong>{toast.title}</strong>
              {toast.detail ? <p>{toast.detail}</p> : null}
            </div>
            <button
              type="button"
              className="toast-close"
              onClick={() => onDismiss(toast.id)}
              aria-label="بستن پیام"
            >
              <X size={15} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
