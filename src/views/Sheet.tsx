import type { ComponentChildren } from 'preact';
import { useRef, useState } from 'preact/hooks';

const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

/**
 * A bottom sheet that eases in and, when closed, eases out before it goes. Children get `close`,
 * which plays the exit first.
 */
export function Sheet({ onClose, class: cls = '', children }: { onClose: () => void; class?: string; children: (close: () => void) => ComponentChildren }) {
  const [out, setOut] = useState(false);
  const gone = useRef(false);
  const close = () => {
    if (gone.current) return;
    gone.current = true;
    if (still()) return onClose();
    setOut(true);
    setTimeout(onClose, 170);
  };
  return (
    <div class={'sheet-bg' + (out ? ' out' : '')} onClick={close}>
      <div class={'sheet ' + cls + (out ? ' out' : '')} onClick={(e) => e.stopPropagation()}>
        {children(close)}
      </div>
    </div>
  );
}
