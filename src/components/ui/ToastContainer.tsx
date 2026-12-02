import React from 'react';
import { AnimatePresence, m } from 'framer-motion';
import { CheckCircle2, Info } from 'lucide-react';

export interface ToastItem {
  id: number;
  message: string;
  kind?: 'success' | 'info';
}

export const ToastContainer: React.FC<{ toasts: ToastItem[] }> = ({ toasts }) => {
  if (toasts.length === 0) return null;

  return (
    <div
      aria-live="polite"
      className="fixed bottom-24 right-6 z-50 flex flex-col gap-2 pointer-events-none"
    >
      <AnimatePresence initial={false}>
        {toasts.map((toast) => (
          <m.div
            key={toast.id}
            initial={{ opacity: 0, y: 10, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 6, scale: 0.96 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="flex items-center gap-2 px-3.5 py-2 rounded-xl bg-[var(--bg-elevated)] border border-[var(--border-subtle)] shadow-2xl text-xs font-medium text-[var(--text-primary)]"
          >
            {toast.kind === 'info' ? (
              <Info className="w-3.5 h-3.5 text-[var(--accent-coral-text)] shrink-0" />
            ) : (
              <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
            )}
            <span>{toast.message}</span>
          </m.div>
        ))}
      </AnimatePresence>
    </div>
  );
};
