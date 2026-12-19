import { useEffect, useState } from 'preact/hooks';
import { dismiss, onToast, toastNow, type Toast as T } from '../toast';

export function Toast() {
  const [t, setT] = useState<T | null>(toastNow());
  useEffect(() => onToast(setT), []);
  if (!t) return null;
  return (
    <div class="toast" role="status" aria-live="polite" key={t.id}>
      <span>{t.msg}</span>
      {t.undo && (
        <button
          onClick={() => {
            t.undo!();
            dismiss();
          }}
        >
          Undo
        </button>
      )}
    </div>
  );
}
