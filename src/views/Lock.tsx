import { useState } from 'preact/hooks';
import { tryUnlock } from '../lock';

/** PIN pad over everything until the right PIN is entered. */
export function Lock() {
  const [pin, setPin] = useState('');
  const [bad, setBad] = useState(false);
  const press = async (d: string) => {
    const p = (pin + d).slice(0, 8);
    setPin(p);
    setBad(false);
    if (p.length >= 4 && (await tryUnlock(p))) return;
    if (p.length >= 8) (setBad(true), setPin(''));
  };
  return (
    <div class="lock" role="dialog" aria-modal="true" aria-label="Memory is locked">
      <h2>Memory</h2>
      <p class="faint" aria-live="polite">{bad ? 'Wrong PIN' : 'Enter your PIN'}</p>
      <div class="pin-dots" aria-hidden="true">
        {Array.from({ length: Math.max(4, pin.length) }, (_, i) => (
          <span class={i < pin.length ? 'on' : ''} key={i} />
        ))}
      </div>
      <div class="pad">
        {['1', '2', '3', '4', '5', '6', '7', '8', '9', '', '0', '⌫'].map((k) =>
          k ? (
            <button key={k} aria-label={k === '⌫' ? 'Delete' : k} onClick={() => (k === '⌫' ? setPin(pin.slice(0, -1)) : press(k))}>
              {k}
            </button>
          ) : (
            <span key="x" />
          ),
        )}
      </div>
    </div>
  );
}
