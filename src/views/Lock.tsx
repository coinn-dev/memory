import { useEffect, useState } from 'preact/hooks';
import { lockWait, setPin as savePin, tryUnlock } from '../lock';
import { settings } from '../settings';

/** PIN pad over everything until the right PIN is entered. */
export function Lock() {
  const [pin, setPin] = useState('');
  const [bad, setBad] = useState(false);
  const [wait, setWait] = useState(lockWait());
  useEffect(() => {
    const t = setInterval(() => setWait(lockWait()), 1000);
    return () => clearInterval(t);
  }, []);
  const press = async (d: string) => {
    if (lockWait() > 0) return setWait(lockWait());
    const p = (pin + d).slice(0, 8);
    setPin(p);
    setBad(false);
    if (p.length >= 4 && (await tryUnlock(p))) return;
    if (p.length >= 8 || lockWait() > 0) (setBad(true), setPin(''), setWait(lockWait()));
  };
  return (
    <div class="lock" role="dialog" aria-modal="true" aria-label="Memory is locked">
      <h2>Memory</h2>
      <p class="faint" aria-live="polite">
        {wait > 0 ? `Too many wrong tries. Try again in ${Math.ceil(wait / 1000)} s` : bad ? 'Wrong PIN' : 'Enter your PIN'}
      </p>
      <div class="pin-dots" aria-hidden="true">
        {Array.from({ length: Math.max(4, pin.length) }, (_, i) => (
          <span class={i < pin.length ? 'on' : ''} key={i} />
        ))}
      </div>
      <button
        class="link faint forgot"
        onClick={async () => {
          const s = settings();
          if (!s.google)
            return alert("Forgot your PIN? Memory isn't signed in with Google on this device, so it can't check it's you. The only way in is to clear Memory's storage in your phone's settings, which erases its notes here (notes that synced are safe on your other devices).");
          try {
            // Prove it's you: sign in to the same Google account, then the PIN is removed (set a new one in Settings).
            const { signIn } = await import('../drive');
            const email = await signIn();
            if (s.googleEmail && email && email.toLowerCase() !== s.googleEmail.toLowerCase()) return alert(`That's a different Google account. Sign in as ${s.googleEmail} to reset the PIN.`);
            await savePin('');
            alert('PIN removed. You can set a new one in Settings → Privacy.');
          } catch (e: any) {
            alert("Couldn't check with Google: " + (e?.message ?? e));
          }
        }}
      >
        Forgot PIN?
      </button>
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
