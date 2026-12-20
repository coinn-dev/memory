/**
 * App lock: a PIN, kept only as a slow salted hash (PBKDF2, 200,000 rounds, a random salt per device).
 * Locks on start and after 2 minutes away. After a run of wrong guesses it makes you wait, longer each
 * time (kept across restarts), so a PIN can't be found by trying them all.
 */
import { settings, setSettings } from './settings';

const AWAY = 2 * 60e3;
let unlocked = false;
let hidden = 0;
const subs = new Set<() => void>();
export const onLock = (f: () => void) => (subs.add(f), () => void subs.delete(f));
export const isLocked = () => !!settings().lockHash && !unlocked;

const hex = (b: ArrayBuffer | Uint8Array) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, '0')).join('');

/** Older versions: one round of SHA-256. Still accepted once, then upgraded. */
async function oldHash(pin: string) {
  return hex(await crypto.subtle.digest('SHA-256', new TextEncoder().encode('memory-lock:' + pin)));
}

async function slowHash(pin: string, salt: string) {
  const key = await crypto.subtle.importKey('raw', new TextEncoder().encode(pin), 'PBKDF2', false, ['deriveBits']);
  const bits = await crypto.subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: new TextEncoder().encode('memory-lock:' + salt), iterations: 200_000 }, key, 256);
  return `p2:${salt}:${hex(bits)}`;
}

async function matches(pin: string, stored: string) {
  if (stored.startsWith('p2:')) return (await slowHash(pin, stored.split(':')[1])) === stored;
  return (await oldHash(pin)) === stored;
}

/* wrong guesses: 12 free (typing a 6-digit PIN checks it at 4, 5 and 6 digits), then 30 s, 1 min, 2 min… */
const FAILS = 'memory.lockFails', UNTIL = 'memory.lockUntil';
const num = (k: string) => Number(localStorage.getItem(k) || 0);

/** How long until the next guess is allowed (ms), 0 when it is. */
export const lockWait = () => Math.max(0, num(UNTIL) - Date.now());

export async function tryUnlock(pin: string): Promise<boolean> {
  if (lockWait() > 0) return false;
  const stored = settings().lockHash;
  if (!(await matches(pin, stored))) {
    const n = num(FAILS) + 1;
    localStorage.setItem(FAILS, String(n));
    if (n >= 12) localStorage.setItem(UNTIL, String(Date.now() + 30e3 * 2 ** Math.min(10, Math.floor((n - 12) / 3))));
    return false;
  }
  localStorage.removeItem(FAILS);
  localStorage.removeItem(UNTIL);
  if (!stored.startsWith('p2:')) setSettings({ lockHash: await slowHash(pin, hex(crypto.getRandomValues(new Uint8Array(16)))) });
  unlocked = true;
  subs.forEach((f) => f());
  return true;
}

export async function setPin(pin: string) {
  localStorage.removeItem(FAILS);
  localStorage.removeItem(UNTIL);
  setSettings({ lockHash: pin ? await slowHash(pin, hex(crypto.getRandomValues(new Uint8Array(16)))) : '' });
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
