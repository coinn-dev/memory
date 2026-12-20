import { privateUnlocked, setSealer, type Note } from './store';
import { setSettings, settings } from './settings';

/*
 * Private notes: each one is encrypted (AES-256-GCM) with a key made from your private-notes password
 * (PBKDF2-SHA-256, 310,000 rounds, a random salt). The password is never stored or synced: only the salt
 * and a small encrypted check value are, so every device can unlock with the same password. Without the
 * password nobody can read them, not Google, not GitHub, not us, and not you either if you forget it.
 * They lock again after 2 minutes away and whenever you lock them.
 */

const ROUNDS = 310_000;
const CHECK = 'memory-private-notes-v1';
const AWAY = 2 * 60e3;
const enc = new TextEncoder();
const dec = new TextDecoder();
const b64 = (b: ArrayBuffer | Uint8Array) => btoa(String.fromCharCode(...new Uint8Array(b)));
const unb64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

async function derive(password: string, salt: string) {
  const base = await crypto.subtle.importKey('raw', enc.encode(password), 'PBKDF2', false, ['deriveKey']);
  return crypto.subtle.deriveKey({ name: 'PBKDF2', hash: 'SHA-256', salt: unb64(salt), iterations: ROUNDS }, base, { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
}

async function sealText(key: CryptoKey, text: string) {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const ct = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, enc.encode(text)));
  const out = new Uint8Array(12 + ct.length);
  out.set(iv);
  out.set(ct, 12);
  return 'v1:' + b64(out);
}

async function openText(key: CryptoKey, sealed: string) {
  const raw = unb64(sealed.replace(/^v1:/, ''));
  return dec.decode(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: raw.slice(0, 12) }, key, raw.slice(12)));
}

/** What gets encrypted: everything except what sync needs to merge (id, times, deleted). */
const KEEP = ['id', 'type', 'created', 'updated', 'deleted', 'vault', 'sealed'] as const;

function sealerFor(key: CryptoKey) {
  return {
    async seal(n: Note): Promise<Note> {
      const secret: any = { ...n };
      for (const k of KEEP) delete secret[k];
      // older versions of Memory see only this: an empty note called "Private note"
      return { id: n.id, type: 'note', title: 'Private note', body: '', items: [], created: n.created, updated: n.updated, vault: true, sealed: await sealText(key, JSON.stringify(secret)) };
    },
    async unseal(n: Note): Promise<Note> {
      const secret = JSON.parse(await openText(key, n.sealed!));
      return { ...secret, id: n.id, type: secret.type ?? 'note', created: n.created, updated: n.updated, vault: true };
    },
  };
}

export const vaultSetUp = () => !!settings().vaultSalt && !!settings().vaultCheck;
export const vaultUnlocked = privateUnlocked;

/** First time: choose the password. */
export async function createVault(password: string) {
  const salt = b64(crypto.getRandomValues(new Uint8Array(16)));
  const key = await derive(password, salt);
  setSettings({ vaultSalt: salt, vaultCheck: await sealText(key, CHECK), aiAt: Date.now() });
  await setSealer(sealerFor(key));
}

/** False when the password is wrong. */
export async function unlockVault(password: string): Promise<boolean> {
  const s = settings();
  if (!s.vaultSalt || !s.vaultCheck) return false;
  const key = await derive(password, s.vaultSalt);
  try {
    if ((await openText(key, s.vaultCheck)) !== CHECK) return false;
  } catch {
    return false;
  }
  await setSealer(sealerFor(key));
  return true;
}

export const lockVault = () => setSealer(null);

/** New password: every private note is encrypted again with it (they must be unlocked first). */
export async function changeVaultPassword(password: string) {
  const { privateNotes, put } = await import('./store');
  const list = privateNotes();
  await createVault(password);
  for (const n of list) put(n);
}

let hidden = 0;
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') hidden = Date.now();
  else if (hidden && Date.now() - hidden > AWAY && vaultUnlocked()) lockVault();
});
