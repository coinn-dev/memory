import { chromeExt, ios, native } from './native';
import { settings } from './settings';

/*
 * OTA updates for the Android app, published as GitHub releases by scripts/release.mjs.
 * update.json = { version, url (web bundle zip), native, apk }. One version number for everything; `native`
 * is the release whose Android shell this one needs (the APK is only offered when that's newer).
 *  - web-only change  -> download bundle zip, apply on next app restart (or tap "Restart").
 *  - native change    -> `native` is bumped, user is offered the new APK.
 *
 * Safety, on the phone:
 *  - A new version that doesn't start properly (no notifyAppReady within 10 s, or it starts in safe mode
 *    after crashes) is rolled back by the updater, remembered as bad, and never downloaded again.
 *  - Older versions stay on the phone as a fallback until the new one has run properly twice (15 s each
 *    without a crash, on two separate starts). Then they're deleted to free space.
 * On the web/desktop PWA the service worker already serves the latest build.
 */

export type Update =
  | { state: 'none' | 'web' }
  | { state: 'ready'; version: string; id: string }
  | { state: 'apk'; version: string; apk: string }
  | { state: 'zip'; version: string; zip: string }
  | { state: 'error'; msg: string };

export const version = __APP_VERSION__;
export const nativeVersion = __NATIVE_VERSION__;

const newer = (a: string, b: string) => {
  const x = a.split('.').map(Number), y = b.split('.').map(Number);
  for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
  return false;
};

let ready: Update | null = null;

// The latest check's result, for the update bar (views/UpdateBar.tsx).
let latest: Update = { state: 'none' };
const subs = new Set<(u: Update) => void>();
export const lastUpdate = () => latest;
export function onUpdate(f: (u: Update) => void) {
  subs.add(f);
  return () => void subs.delete(f);
}
const tell = (u: Update) => {
  if (u.state === 'apk' || u.state === 'ready' || u.state === 'zip' || latest.state === 'apk' || latest.state === 'ready' || latest.state === 'zip') {
    if (u.state !== 'error') latest = u;
  }
  subs.forEach((f) => f(latest));
  return u;
};

export async function checkUpdate(): Promise<Update> {
  return tell(await check());
}

async function check(): Promise<Update> {
  if (chromeExt) {
    // Chromebook: an extension added by hand can't replace itself, so say when there's a new one to download.
    const url = settings().updateUrl;
    if (!url) return { state: 'none' };
    try {
      const m = await (await import('./updsig')).verifiedManifest(await (await fetch(url, { cache: 'no-store' })).json());
      return m.chromebook && newer(m.version, version) ? { state: 'zip', version: m.version, zip: m.chromebook } : { state: 'none' };
    } catch (e: any) {
      return { state: 'error', msg: e.message || String(e) };
    }
  }
  if (!native) {
    await (await navigator.serviceWorker?.getRegistration())?.update().catch(() => {});
    return { state: 'web' };
  }
  if (ready) return ready;
  const url = settings().updateUrl;
  if (!url) return { state: 'error', msg: 'No update URL set' };
  try {
    const { CapacitorHttp } = await import('@capacitor/core');
    // GitHub serves it as a download (and redirects), so read text and parse it here.
    const r = await CapacitorHttp.get({ url, responseType: 'text', headers: { 'Cache-Control': 'no-cache' } });
    if (r.status >= 400) throw new Error(`HTTP ${r.status}`);
    const m = await (await import('./updsig')).verifiedManifest(typeof r.data === 'string' ? JSON.parse(r.data) : r.data);
    const { App } = await import('@capacitor/app');
    const installed = (await App.getInfo()).version;
    // An APK only helps on Android; an iPhone gets new app versions from AltStore/TestFlight, and the web
    // part of each release silently like Android.
    if (!ios && m.native && newer(m.native, installed)) return { state: 'apk', version: m.version, apk: m.apk };
    const running = (await current()) ?? version;
    if (!newer(m.version, running)) return { state: 'none' };
    if (bad().includes(m.version)) return { state: 'none' }; // this one failed here before: wait for the next
    const { CapacitorUpdater } = await import('@capgo/capacitor-updater');
    const queued = await CapacitorUpdater.getNextBundle().catch(() => null);
    if (queued && queued.version === m.version) return (ready = { state: 'ready', version: m.version, id: queued.id });
    const b = await CapacitorUpdater.download({ url: m.url, version: m.version, checksum: m.checksum ?? '' }); // updater checks the zip's SHA-256
    await CapacitorUpdater.next({ id: b.id }); // applied automatically when the app is next backgrounded
    return (ready = { state: 'ready', version: m.version, id: b.id });
  } catch (e: any) {
    return { state: 'error', msg: e.message || String(e) };
  }
}

export async function applyNow(id: string) {
  const { CapacitorUpdater } = await import('@capgo/capacitor-updater');
  await CapacitorUpdater.set({ id });
}

const KEY = 'memory.ota';
interface Health {
  version: string;
  good: number; // separate starts that ran 15 s without crashing
  cleaned?: boolean;
  bad?: string[]; // versions that failed to start here
}
const health = (): Health => {
  try {
    return { version: '', good: 0, ...JSON.parse(localStorage.getItem(KEY) || '{}') };
  } catch {
    return { version: '', good: 0 };
  }
};
const save = (h: Health) => localStorage.setItem(KEY, JSON.stringify(h));
const bad = () => health().bad ?? [];

/** The running bundle's version ("builtin" means the one inside the APK). */
async function current(): Promise<string | null> {
  try {
    const { CapacitorUpdater } = await import('@capgo/capacitor-updater');
    const c = await CapacitorUpdater.current();
    return c.bundle.id === 'builtin' ? version : c.bundle.version;
  } catch {
    return null;
  }
}

/** Call once the app has started fine (not in safe mode). Without it, a new bundle is rolled back. */
export async function startOta() {
  if (chromeExt) {
    let last = 0;
    const auto = () => Date.now() - last > 6 * 3600e3 && ((last = Date.now()), checkUpdate());
    setTimeout(auto, 5000);
    document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && auto());
    return;
  }
  if (!native) return;
  const { CapacitorUpdater } = await import('@capgo/capacitor-updater');
  // A version that was rolled back: remember it so it isn't downloaded again.
  try {
    const f = await CapacitorUpdater.getFailedUpdate();
    const v = (f as any)?.bundle?.version;
    if (v) {
      const h = health();
      save({ ...h, bad: [...new Set([...(h.bad ?? []), v])].slice(-10) });
    }
  } catch {}
  await CapacitorUpdater.notifyAppReady(); // tells the updater this bundle booted fine (else it rolls back)
  // Check by itself: soon after start, then whenever Memory is opened again (at most every 3 hours).
  let last = 0;
  const auto = () => {
    if (Date.now() - last < 3 * 3600e3) return;
    last = Date.now();
    checkUpdate();
  };
  setTimeout(auto, 5000);
  document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && auto());
}

/**
 * Call after the app has been running fine for a while. Counts good starts of this version, and after
 * two, deletes older and failed versions so only this one (plus the one inside the APK) is kept.
 */
export async function otaStable() {
  if (!native) return;
  const v = (await current()) ?? version;
  let h = health();
  h = h.version === v ? { ...h, good: h.good + 1 } : { ...h, version: v, good: 1, cleaned: false };
  save(h);
  if (h.good < 2 || h.cleaned) return;
  try {
    const { CapacitorUpdater } = await import('@capgo/capacitor-updater');
    const [{ bundle: cur }, next, { bundles }] = await Promise.all([CapacitorUpdater.current(), CapacitorUpdater.getNextBundle().catch(() => null), CapacitorUpdater.list()]);
    for (const b of bundles) {
      if (b.id === 'builtin' || b.id === cur.id || b.id === next?.id || b.status === 'downloading') continue;
      // only what's behind us: older versions, and ones that failed
      if (b.status === 'error' || !newer(b.version, v)) await CapacitorUpdater.delete({ id: b.id }).catch(() => {});
    }
    save({ ...health(), cleaned: true });
  } catch {}
}

/**
 * Installs a new app version without leaving copies in Downloads: Memory fetches it into its own
 * private folder and opens Android's installer. The first time, Android asks to allow Memory to
 * install its updates. Returns a message to show, or ''. Older app versions fall back to the browser.
 */
export async function installApk(url: string): Promise<string> {
  try {
    const { registerPlugin } = await import('@capacitor/core');
    const r = await (registerPlugin('Diag') as any).installApk({ url });
    return r?.needsPermission ? 'Allow Memory to install its updates, then tap Install again' : '';
  } catch (e: any) {
    if (/not implemented|installApk/i.test(String(e?.message))) {
      location.href = url;
      return '';
    }
    return "Couldn't download the update: " + (e?.message ?? e);
  }
}
