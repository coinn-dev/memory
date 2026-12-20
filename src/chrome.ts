import { chromeExt } from './native';

/*
 * The page side of the Chrome extension (Chromebooks). The background worker (extension/background.ts)
 * shows reminders and keeps the wallpaper while Memory's window is closed; the two talk through
 * chrome.storage.local.
 */

const c = (globalThis as any).chrome;

export async function extGet<T>(key: string, d: T): Promise<T> {
  if (!chromeExt) return d;
  const r = await c.storage.local.get(key);
  return (r?.[key] ?? d) as T;
}

export async function extSet(values: Record<string, unknown>) {
  if (!chromeExt) return;
  await c.storage.local.set(values);
}

/** Done and other buttons pressed on notifications while Memory was closed (and live while it's open). */
export function onExtActions(apply: (a: { type: string; noteId?: string; itemId?: string }) => void) {
  if (!chromeExt) return;
  const take = async () => {
    const list = await extGet<any[]>('actions', []);
    if (!list.length) return;
    await extSet({ actions: [] });
    list.forEach(apply);
  };
  take();
  c.storage.onChanged.addListener((ch: any, area: string) => area === 'local' && ch.actions?.newValue?.length && take());
}

/** Google sign-in through Chrome (the account the Chromebook is signed in with). */
export const extAuth = {
  async authorize({ interactive, scopes }: { interactive?: boolean; scopes?: string[] }) {
    const r = await c.identity.getAuthToken({ interactive: !!interactive, scopes: scopes ?? ['https://www.googleapis.com/auth/drive.appdata'] });
    const token = typeof r === 'string' ? r : r?.token;
    if (!token) throw new Error(interactive ? 'Sign-in was cancelled' : 'Needs sign-in');
    return { accessToken: token };
  },
  async signOut() {
    await c.identity.clearAllCachedAuthTokens?.();
  },
};

/** Follows a value the background keeps (e.g. how setting the wallpaper went). */
export function watchExt<T>(key: string, f: (v: T | undefined) => void) {
  if (!chromeExt) return () => {};
  extGet<T | undefined>(key, undefined).then(f);
  const l = (ch: any, area: string) => area === 'local' && ch[key] && f(ch[key].newValue);
  c.storage.onChanged.addListener(l);
  return () => c.storage.onChanged.removeListener(l);
}

/** The connected screens, for picking where the wallpaper fits best. */
export async function extScreens(): Promise<{ id: string; name: string }[]> {
  if (!chromeExt || !c.system?.display) return [];
  const ds = await c.system.display.getInfo();
  return ds
    .filter((d: any) => d.isEnabled !== false)
    .map((d: any, i: number) => ({ id: d.id, name: `${d.isInternal ? 'Laptop screen' : d.name || `Screen ${i + 1}`} (${d.bounds.width}×${d.bounds.height})` }));
}

/** The background asks Memory's open window to show a note (a reminder was clicked). */
export function startExt() {
  if (!chromeExt) return;
  c.runtime.onMessage.addListener((m: any) => {
    if (typeof m?.go === 'string') location.hash = m.go;
  });
}
