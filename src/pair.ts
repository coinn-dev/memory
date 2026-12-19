import { create, put } from './store';
import { parseWhen } from './when';
import { setSettings, settings } from './settings';
import { syncNow } from './sync';
import { go } from './router';

/*
 * Pairing: one device that already syncs hands its GitHub token, gist id and Gemini key to another as a
 * short code ("MEM1-…") or a memory://pair link (the PC shows it as a QR code for the phone camera).
 * The code IS the key to your notes: only ever give it to your own devices.
 */

const PREFIX = 'MEM1-';

interface Pair {
  t: string; // GitHub token
  g?: string; // gist id
  k?: string; // Gemini key
  m?: string; // Gemini model
}

const b64url = (s: string) => btoa(unescape(encodeURIComponent(s))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const unb64url = (s: string) => decodeURIComponent(escape(atob(s.replace(/-/g, '+').replace(/_/g, '/'))));

/** This device's pairing code, or '' when sync isn't set up. */
export function pairCode(withAi = true): string {
  const s = settings();
  if (!s.ghToken) return '';
  const p: Pair = { t: s.ghToken, ...(s.gistId && { g: s.gistId }), ...(withAi && s.geminiKey && { k: s.geminiKey, m: s.model }) };
  return PREFIX + b64url(JSON.stringify(p));
}

export const pairLink = (code: string) => `memory://pair?c=${code}`;

/** Accepts a code, a memory://pair link, or a #/pair/ URL. Returns an error message or ''. */
export function applyPair(input: string): string {
  const m = /MEM1-[A-Za-z0-9_-]+/.exec(input.trim());
  if (!m) return "That isn't a Memory pairing code.";
  let p: Pair;
  try {
    p = JSON.parse(unb64url(m[0].slice(PREFIX.length)));
  } catch {
    return 'That pairing code is damaged. Copy it again.';
  }
  if (!p?.t) return 'That pairing code has no sync key.';
  setSettings({ ghToken: p.t, gistId: p.g ?? '', syncError: '', ...(p.k && !settings().geminiKey && { geminiKey: p.k }), ...(p.m && !settings().geminiKey && { model: p.m }) });
  syncNow();
  return '';
}

/** GitHub's "new token" page with only the gist permission ticked. */
export const TOKEN_URL = 'https://github.com/settings/tokens/new?scopes=gist&description=Memory%20sync';

/**
 * memory:// links from the PC's QR code and the home-screen widget:
 * pair?c=…, note/<id>, day/<yyyy-mm-dd>, add?day=<yyyy-mm-dd>, ramble, calendar.
 */
export function openLink(url: string) {
  const m = /^memory:\/\/([^?#]*)(?:\?([^#]*))?/i.exec(url);
  if (!m) return;
  const path = m[1].replace(/^\/+|\/+$/g, '');
  const q = new URLSearchParams(m[2] ?? '');
  if (path === 'pair') {
    const err = applyPair(q.get('c') ?? '');
    go('settings');
    setTimeout(() => alert(err || 'Paired. Your notes are syncing to this phone now.'), 300);
  } else if (path.startsWith('note/')) go(path);
  else if (path.startsWith('day/')) go('calendar/' + path.slice(4));
  else if (path === 'add') go('calendar/' + (q.get('day') ?? '') + '/add');
  else if (path === 'new') go('note/' + create('note').id);
  else if (path === 'share') {
    // shared from another app: first line = title, rest = text; "dentist tue 3pm" gets its time
    const [first, ...rest] = (q.get('text') ?? '').trim().split('\n');
    const n = create('note', first.slice(0, 200));
    const w = parseWhen(first);
    put({ ...n, title: w ? w.text : first.slice(0, 200), body: rest.join('\n').trim(), ...(w && { due: w.due, slot: w.slot, repeat: w.repeat ?? '' }) });
    go('note/' + n.id);
  }
  else if (path === 'ramble' || path === 'calendar' || path === 'home') go(path);
}
