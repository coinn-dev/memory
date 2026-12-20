import { googleAuth as native, chromeExt } from './native'; // Google sign-in: Android plugin or Chrome (PC has its own)

/*
 * Google Drive storage for sync: a hidden "app data" folder in the person's own Drive that only Memory
 * can see (scope drive.appdata). Signing in happens natively on Android (Google's account sheet);
 * access tokens last an hour and are renewed silently.
 */

const FILES = 'https://www.googleapis.com/drive/v3/files';
const UPLOAD = 'https://www.googleapis.com/upload/drive/v3/files';

export interface DriveFile {
  id: string;
  name: string;
  createdTime?: string;
}

let plugin: any;
async function auth() {
  if (!native) throw new Error('Google sign-in works in the Android app, on a Chromebook and on the PC (not on iPhone yet).');
  if (chromeExt) return { x: (await import('./chrome')).extAuth };
  if (!plugin) {
    const { registerPlugin, Capacitor } = await import('@capacitor/core');
    // Older installs of the app don't have Google sign-in inside yet: only a new APK adds it.
    if (!Capacitor.isPluginAvailable('GoogleAuth')) throw new Error('Google sign-in needs the newer Memory app. Install the update first (the bar at the bottom, or Settings → Updates).');
    plugin = registerPlugin('GoogleAuth');
  }
  // Wrapped: a Capacitor plugin can't be returned from an async function (awaiting it calls the plugin's
  // made-up `then` method and never settles).
  return { x: plugin };
}

let cached: { token: string; exp: number } | null = null;

/** Shows Google's sign-in sheet if needed. Returns the account's email when Google tells us. */
export async function signIn(): Promise<string> {
  const p = (await auth()).x;
  // Never leave the button stuck on "Signing in…": give up after 2 minutes with a reason.
  const r: any = await Promise.race([
    p.authorize({ interactive: true }),
    new Promise((_, no) => setTimeout(() => no(new Error("Google didn't answer. Check your connection and try again.")), 120e3)),
  ]);
  cached = { token: r.accessToken, exp: Date.now() + 50 * 60e3 };
  try {
    const about = await call('https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)');
    return (await about.json())?.user?.emailAddress ?? '';
  } catch {
    return '';
  }
}

export async function signOut() {
  const t = cached?.token;
  cached = null;
  try {
    await (await auth()).x.signOut();
  } catch {}
  if (t) fetch('https://oauth2.googleapis.com/revoke?token=' + encodeURIComponent(t), { method: 'POST' }).catch(() => {});
}

async function token(): Promise<string> {
  if (cached && cached.exp > Date.now()) return cached.token;
  try {
    const r = await (await auth()).x.authorize({ interactive: false });
    cached = { token: r.accessToken, exp: Date.now() + 50 * 60e3 };
    return r.accessToken;
  } catch (e: any) {
    const err = new Error(/consent|resolution|sign/i.test(String(e?.message)) ? 'Google needs you to sign in again (Settings → Sync).' : 'Google sign-in: ' + (e?.message ?? e));
    (err as any).signin = true;
    throw err;
  }
}

/** An access token for other Google scopes (asked for on their own, so Drive sync never needs them). */
const tokens = new Map<string, { token: string; exp: number }>();
export async function googleToken(scopes: string[], interactive = false): Promise<string> {
  const k = scopes.join(' ');
  const c = tokens.get(k);
  if (c && c.exp > Date.now()) return c.token;
  const p = (await auth()).x;
  try {
    const r: any = await Promise.race([
      p.authorize({ interactive, scopes }),
      new Promise((_, no) => setTimeout(() => no(new Error("Google didn't answer. Check your connection and try again.")), interactive ? 120e3 : 20e3)),
    ]);
    tokens.set(k, { token: r.accessToken, exp: Date.now() + 50 * 60e3 });
    return r.accessToken;
  } catch (e: any) {
    if (interactive) throw e;
    const err = new Error('Google Calendar needs you to connect it again (Calendar settings → Google).');
    (err as any).signin = true;
    throw err;
  }
}

/** A Google API request with that scope's token, renewed once if it expired. */
export async function googleFetch(scopes: string[], url: string, init: RequestInit = {}, retry = true): Promise<Response> {
  const r = await fetch(url, { ...init, cache: 'no-store', headers: { ...(init.headers ?? {}), Authorization: `Bearer ${await googleToken(scopes)}` } });
  if (r.status === 401 && retry) {
    tokens.delete(scopes.join(' '));
    return googleFetch(scopes, url, init, false);
  }
  return r;
}

/** One Drive request, renewing the token once if Google says it expired. */
async function call(url: string, init: RequestInit = {}, retry = true): Promise<Response> {
  const r = await fetch(url, { ...init, cache: 'no-store', headers: { ...(init.headers ?? {}), Authorization: `Bearer ${await token()}` } });
  if (r.status === 401 && retry) {
    cached = null;
    return call(url, init, false);
  }
  if (!r.ok && r.status !== 404) throw new Error(`Google Drive ${r.status}`);
  return r;
}

const q = (s: string) => s.replace(/\\/g, '\\\\').replace(/'/g, "\\'");

/** Files in the app folder with this exact name (oldest first), or whose name starts with `prefix*`. */
export async function list(name: string): Promise<DriveFile[]> {
  const cond = name.endsWith('*') ? `name contains '${q(name.slice(0, -1))}'` : `name = '${q(name)}'`;
  const url = `${FILES}?spaces=appDataFolder&pageSize=200&orderBy=createdTime&fields=files(id,name,createdTime)&q=${encodeURIComponent(cond + ' and trashed = false')}`;
  return (await (await call(url)).json()).files ?? [];
}

export async function read(id: string): Promise<string> {
  const r = await call(`${FILES}/${id}?alt=media`);
  return r.status === 404 ? '' : r.text();
}

export async function create(name: string, text: string): Promise<string> {
  const b = 'memory' + Math.random().toString(36).slice(2);
  const body =
    `--${b}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n${JSON.stringify({ name, parents: ['appDataFolder'] })}\r\n` +
    `--${b}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n${text}\r\n--${b}--`;
  const r = await call(`${UPLOAD}?uploadType=multipart&fields=id`, { method: 'POST', headers: { 'Content-Type': `multipart/related; boundary=${b}` }, body });
  return (await r.json()).id;
}

export async function update(id: string, text: string) {
  await call(`${UPLOAD}/${id}?uploadType=media`, { method: 'PATCH', headers: { 'Content-Type': 'application/json; charset=UTF-8' }, body: text });
}

export async function remove(id: string) {
  await call(`${FILES}/${id}`, { method: 'DELETE' });
}
