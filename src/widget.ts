import { settings, subscribeSettings } from './settings';
import { android as native, chromeExt } from './native'; // the widget is Android-only; the wallpaper also on Chromebooks
import { mark } from './diag';
import { all, colorOf, subscribe, toggleItem } from './store';
import { calPrefs, entries, gist, subscribeCal, type Entry } from './cal';
import { preview } from './views/NoteRow';

/*
 * The Android home-screen widget (native code in android/…/MemoryWidget.java) can't run the app, so the
 * app hands it a snapshot after every change, and applies tick-offs made on the widget when it opens.
 */

const DAY = 864e5;
let plugin: any;

async function bridge(): Promise<any> {
  if (!native) return null;
  if (!plugin) {
    const { registerPlugin } = await import('@capacitor/core');
    plugin = registerPlugin('MemoryWidget');
  }
  // Wrapped: a Capacitor plugin can't be returned from an async function (awaiting it calls the plugin's
  // made-up `then` method and never settles).
  return { x: plugin };
}

const ymd = (t: number) => {
  const d = new Date(t);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
};

function snapshot() {
  const today = new Date().setHours(0, 0, 0, 0);
  const list = entries(today - 7 * DAY, today + 43 * DAY);
  const out = list.map((e: Entry) => ({
    k: e.key,
    t: e.title,
    s: e.start,
    e: e.end,
    ...(e.allDay && { ad: true }),
    ...(e.slot && { sl: e.slot }),
    ...(e.src === 'memory' ? { c: e.color ?? 'ink' } : { h: e.hl ?? 'sky' }),
    ...((e.noteId ?? e.detail?.noteId) && { n: e.noteId ?? e.detail!.noteId }),
    ...(e.itemId && { i: e.itemId }),
    ...(e.check && { ck: true }),
    ...(e.detail && { d: e.detail.text }),
    ...(e.where && { w: e.where }),
  }));
  // a few dots per day for the month grid (this month ± a little)
  const marks: Record<string, string[]> = {};
  const first = new Date(new Date(today).setDate(1)).getTime();
  for (const e of entries(first - 7 * DAY, first + 45 * DAY)) {
    for (let d = new Date(e.start).setHours(0, 0, 0, 0), n = 0; n < 31 && d < Math.max(e.end, e.start + 1); d += DAY, n++) {
      const m = (marks[ymd(d)] ??= []);
      if (m.length < 3) m.push(e.src === 'memory' ? 'c:' + (e.color ?? 'ink') : 'h:' + (e.hl ?? 'sky'));
    }
  }
  const spare = all()
    .filter((n) => n.spare)
    .slice(0, 20)
    .map((n) => ({ n: n.id, t: n.title, c: colorOf(n), p: n.type === 'note' ? gist(n) : preview(n) }));
  return { v: 1, at: Date.now(), weekStart: calPrefs().weekStart, style: settings().calStyle || 'east', entries: out, marks, spare };
}

let timer: ReturnType<typeof setTimeout> | undefined;
async function push() {
  const p = (await bridge())?.x;
  if (!p) return;
  try {
    const data = JSON.stringify(snapshot());
    mark(`widget: sending ${Math.round(data.length / 1024)} KB`);
    await p.update({ data });
    mark('widget: updated');
  } catch {
    // an older APK without the widget: nothing to do
  }
}

/** Tick-offs made on the widget while the app was closed. */
async function pull() {
  const p = (await bridge())?.x;
  if (!p) return;
  try {
    const { actions } = await p.takeActions();
    for (const a of actions ?? []) if (a?.n && a?.i) toggleItem(a.n, a.i);
  } catch {}
}

/**
 * Chromebook: what the wallpaper shows, for the extension's background worker, which draws it and
 * keeps it current (at midnight too) while Memory's window is closed.
 */
/** What the desk card shows (wallpaper and Desk view), sized for a W×H picture. */
export function deskData(W: number, H: number) {
  const s = snapshot();
  const now = Date.now();
  return {
    on: !!settings().wallpaper,
    style: s.style,
    weekStart: s.weekStart,
    marks: s.marks,
    entries: s.entries.filter((e) => Math.max(e.e, e.s) >= new Date(now).setHours(0, 0, 0, 0) && e.s < now + 15 * DAY).slice(0, 60),
    W,
    H,
    dpr: devicePixelRatio || 1,
    dark: matchMedia('(prefers-color-scheme: dark)').matches,
    at: now,
  };
}

async function pushWall(set = false) {
  const s = snapshot();
  const now = Date.now();
  const dpr = devicePixelRatio || 1;
  const { extSet } = await import('./chrome');
  await extSet({
    wall: {
      on: !!settings().wallpaper,
      style: s.style,
      weekStart: s.weekStart,
      marks: s.marks,
      entries: s.entries.filter((e) => Math.max(e.e, e.s) >= new Date(now).setHours(0, 0, 0, 0) && e.s < now + 15 * DAY).slice(0, 60),
      W: Math.round(screen.width * dpr),
      H: Math.round(screen.height * dpr),
      dpr,
      dark: matchMedia('(prefers-color-scheme: dark)').matches,
      at: now,
      screen: settings().wallScreen || undefined,
      ...(set ? { set: now } : { set: (await (await import('./chrome')).extGet<any>('wall', {}))?.set }),
    },
  });
}

export function startWidget() {
  if (chromeExt) {
    const soon = () => (clearTimeout(timer), (timer = setTimeout(() => pushWall().catch(() => {}), 1200)));
    subscribe(soon);
    subscribeCal(soon);
    subscribeSettings(soon);
    soon();
    // When ChromeOS only lets the window (not the background) change the wallpaper, do it from here.
    import('./chrome').then(({ watchExt }) =>
      watchExt<any>('wallStatus', async (st) => {
        if (!st?.page || !settings().wallpaper) return;
        const c = (globalThis as any).chrome;
        if (c.wallpaper?.setWallpaper) return (await import('../extension/wallpaper')).applyWallpaper(c, true);
        const granted = await c.permissions?.contains?.({ permissions: ['wallpaper'] }).catch(() => undefined);
        const os = (navigator.userAgent.match(/CrOS [^)]*/) ?? ['not ChromeOS'])[0];
        await c.storage.local.set({
          wallStatus: {
            ok: false,
            at: Date.now(),
            err: granted === false ? `Memory wasn't given the wallpaper permission. Press Reload on chrome://extensions (${os})` : `this Chromebook doesn't let apps change the wallpaper. If a school or work manages it, its admin may have locked the wallpaper (${os}). Desk view in Settings → Chromebook shows the same card instead`,
          },
        });
      }),
    );
    return;
  }
  if (!native) return;
  const soon = () => (clearTimeout(timer), (timer = setTimeout(push, 1200)));
  subscribe(soon);
  // a new calendar style redraws the widget
  let style = settings().calStyle;
  subscribeSettings(() => settings().calStyle !== style && ((style = settings().calStyle), soon()));
  subscribeCal(soon);
  pull().then(push);
  document.addEventListener('visibilitychange', () => (document.visibilityState === 'visible' ? pull().then(soon) : push()));
}

/** The desk card as the wallpaper (Chromebooks and tablets), kept up to date by the app's native side. */
export async function setWallpaper(on: boolean) {
  if (chromeExt) return pushWall(true);
  const b = await bridge();
  if (!b) return;
  await b.x.setWallpaper({ on });
}
