/** App lock: a PIN, kept only as a salted SHA-256 hash. Locks on start and after 2 minutes away. */
import { settings, setSettings } from './settings';

const AWAY = 2 * 60e3;
let unlocked = false;
let hidden = 0;
const subs = new Set<() => void>();
export const onLock = (f: () => void) => (subs.add(f), () => void subs.delete(f));
export const isLocked = () => !!settings().lockHash && !unlocked;

async function hash(pin: string) {
  const b = await crypto.subtle.digest('SHA-256', new TextEncoder().encode('memory-lock:' + pin));
  return [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, '0')).join('');
}

export async function tryUnlock(pin: string): Promise<boolean> {
  if ((await hash(pin)) !== settings().lockHash) return false;
  unlocked = true;
  subs.forEach((f) => f());
  return true;
}

export async function setPin(pin: string) {
  setSettings({ lockHash: pin ? await hash(pin) : '' });
  unlocked = true;
  subs.forEach((f) => f());
}

document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') hidden = Date.now();
  else if (hidden && Date.now() - hidden > AWAY && settings().lockHash) {
    unlocked = false;
    subs.forEach((f) => f());
  }
});
