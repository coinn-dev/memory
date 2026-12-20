/// <reference types="chrome" />
import { drawWallpaper, type Wall } from './wallpaper';

/*
 * Memory's background on a Chromebook. Memory itself runs in its own window (index.html); this worker
 * opens that window (toolbar button, Ctrl+Shift+M, at sign-in), shows reminders while the window is
 * closed, and keeps the wallpaper current. The window hands it reminders and the wallpaper's contents
 * through chrome.storage.local; buttons pressed on reminders go back the same way.
 */

interface Rem {
  id: number;
  title: string;
  body: string;
  at: number;
  noteId?: string;
  itemId?: string;
  kind: 'task' | 'go' | 'note' | 'info';
  nav?: string;
}

const store = chrome.storage.local;

/* ---------- Memory's window ---------- */

async function openMemory(hash = '') {
  const { win } = await chrome.storage.session.get('win');
  if (typeof win === 'number') {
    try {
      await chrome.windows.update(win, { focused: true, state: 'maximized' });
      if (hash) chrome.runtime.sendMessage({ go: hash }).catch(() => {});
      return;
    } catch {
      /* closed */
    }
  }
  const w = await chrome.windows.create({ url: chrome.runtime.getURL('index.html' + (hash ? '#' + hash : '')), type: 'popup', state: 'maximized', focused: true });
  await chrome.storage.session.set({ win: w?.id });
}

chrome.action.onClicked.addListener(() => openMemory());
chrome.commands.onCommand.addListener((c) => c === 'open' && openMemory());
chrome.runtime.onStartup.addListener(async () => {
  const { openAtStart = true } = await store.get('openAtStart');
  if (openAtStart) openMemory();
  midnight();
  renderWallpaper(true);
});
chrome.runtime.onInstalled.addListener((d) => {
  if (d.reason === 'install') openMemory();
  midnight();
});

/* ---------- reminders ---------- */

const BUTTONS: Record<Rem['kind'], { id: string; title: string }[]> = {
  task: [
    { id: 'done', title: 'Done' },
    { id: 'snooze', title: 'In 1 hour' },
  ],
  go: [
    { id: 'nav', title: 'Directions' },
    { id: 'done', title: 'Done' },
  ],
  note: [{ id: 'snooze', title: 'In 1 hour' }],
  info: [],
};

async function schedule() {
  const { reminders = [], snoozed = [] } = (await store.get(['reminders', 'snoozed'])) as { reminders?: Rem[]; snoozed?: Rem[] };
  const now = Date.now();
  const keep = snoozed.filter((r) => r.at > now);
  if (keep.length !== snoozed.length) await store.set({ snoozed: keep });
  for (const a of await chrome.alarms.getAll()) if (a.name.startsWith('r:')) await chrome.alarms.clear(a.name);
  for (const r of [...reminders, ...keep]) if (r.at > now) chrome.alarms.create('r:' + r.id, { when: r.at });
}

async function fire(id: number) {
  const { reminders = [], snoozed = [] } = (await store.get(['reminders', 'snoozed'])) as { reminders?: Rem[]; snoozed?: Rem[] };
  const r = [...snoozed, ...reminders].find((x) => x.id === id);
  if (!r) return;
  const nid = `m:${r.id}:${Date.now()}`;
  const buttons = BUTTONS[r.kind].map(({ title }) => ({ title }));
  chrome.notifications.create(nid, {
    type: 'basic',
    iconUrl: chrome.runtime.getURL('icons/icon128.png'),
    title: r.title,
    message: r.body || ' ',
    priority: 2,
    ...(buttons.length && { buttons }),
  });
  const { shown = {} } = (await store.get('shown')) as { shown?: Record<string, Rem> };
  shown[nid] = r;
  // keep the last 50
  const keys = Object.keys(shown);
  for (const k of keys.slice(0, Math.max(0, keys.length - 50))) delete shown[k];
  await store.set({ shown });
}

async function shownRem(nid: string): Promise<Rem | undefined> {
  const { shown = {} } = (await store.get('shown')) as { shown?: Record<string, Rem> };
  return shown[nid];
}

chrome.notifications.onButtonClicked.addListener(async (nid, i) => {
  const r = await shownRem(nid);
  chrome.notifications.clear(nid);
  if (!r) return;
  const b = BUTTONS[r.kind][i]?.id;
  if (b === 'done') {
    const { actions = [] } = (await store.get('actions')) as { actions?: object[] };
    await store.set({ actions: [...actions, { type: 'done', noteId: r.noteId, itemId: r.itemId }] });
  } else if (b === 'snooze') {
    const again: Rem = { ...r, id: (r.id * 31 + Date.now()) & 0x7fffffff, at: Date.now() + 3600e3 };
    const { snoozed = [] } = (await store.get('snoozed')) as { snoozed?: Rem[] };
    await store.set({ snoozed: [...snoozed, again] });
    chrome.alarms.create('r:' + again.id, { when: again.at });
  } else if (b === 'nav' && r.nav) {
    chrome.tabs.create({ url: r.nav });
  }
});

chrome.notifications.onClicked.addListener(async (nid) => {
  const r = await shownRem(nid);
  chrome.notifications.clear(nid);
  openMemory(r?.noteId ? '/note/' + r.noteId : '/home');
});

/* ---------- the wallpaper ---------- */

/**
 * The screens: the picture is made for the biggest one, and the card goes where every screen shows it.
 * ChromeOS shows one wallpaper on all screens (laptop and external monitors), filling each one.
 */
async function screens(wall: Wall) {
  try {
    const ds = await chrome.system.display.getInfo();
    const on = ds.filter((d) => d.isEnabled !== false);
    if (on.length) {
      // real pixels from the screen's current mode (bounds are in scaled units)
      const px = on.filter((d) => !wall.screen || d.id === wall.screen || !on.some((x) => x.id === wall.screen)).map((d) => {
        const m = d.modes?.find((x) => x.isSelected);
        const w = m?.widthInNativePixels || Math.round(d.bounds.width * (m?.deviceScaleFactor || 1));
        const h = m?.heightInNativePixels || Math.round(d.bounds.height * (m?.deviceScaleFactor || 1));
        const rotated = d.rotation === 90 || d.rotation === 270;
        return { w: rotated ? h : w, h: rotated ? w : h, s: Math.max(1, w / Math.max(1, d.bounds.width)) };
      });
      const big = px.reduce((a, b) => (b.w * b.h > a.w * a.h ? b : a));
      // the narrowest and the flattest shapes decide what's cropped away
      const minAspect = Math.min(...px.map((p) => p.w / p.h));
      const maxAspect = Math.max(...px.map((p) => p.w / p.h));
      const W = big.w, H = big.h, a = W / H;
      let safe = { x: 0, y: 0, w: W, h: H };
      if (minAspect < a) safe = { ...safe, w: Math.round(H * minAspect), x: Math.round((W - H * minAspect) / 2) };
      if (maxAspect > a) safe = { ...safe, h: Math.round(W / maxAspect), y: Math.round((H - W / maxAspect) / 2) };
      return { W, H, dpr: big.s, safe, count: on.length };
    }
  } catch {
    /* not on ChromeOS */
  }
  return { W: wall.W, H: wall.H, dpr: wall.dpr, safe: undefined, count: 1 };
}

async function renderWallpaper(force = false) {
  const { wall, wallKey } = (await store.get(['wall', 'wallKey'])) as { wall?: Wall; wallKey?: string };
  if (!wall?.on) return;
  if (!chrome.wallpaper) {
    await store.set({ wallStatus: { ok: false, at: Date.now(), err: 'Only a Chromebook can set the wallpaper from Memory' } });
    return;
  }
  const now = Date.now();
  const sc = await screens(wall);
  const key = [new Date(now).toDateString(), JSON.stringify(wall.entries), JSON.stringify(wall.marks), wall.style, wall.weekStart, sc.W, sc.H, JSON.stringify(sc.safe), wall.dark, wall.set].join('|');
  if (!force && key === wallKey) return;
  try {
    const cv = drawWallpaper({ ...wall, W: sc.W, H: sc.H, dpr: sc.dpr }, now, sc.safe);
    const blob = await cv.convertToBlob({ type: 'image/png' });
    await chrome.wallpaper.setWallpaper({ data: await blob.arrayBuffer(), layout: 'CENTER_CROPPED', filename: 'memory-wallpaper.png' });
    await store.set({ wallKey: key, wallStatus: { ok: true, at: now, screens: sc.count, size: `${sc.W}×${sc.H}` } });
  } catch (e) {
    await store.set({ wallStatus: { ok: false, at: now, err: String((e as Error)?.message ?? e) } });
  }
}

// A screen plugged in or taken away: make the picture fit again.
chrome.system?.display?.onDisplayChanged?.addListener(() => renderWallpaper());

/** Redraw just after midnight, so today's page turns even when Memory hasn't been opened. */
function midnight() {
  const d = new Date();
  d.setHours(24, 1, 0, 0);
  chrome.alarms.create('midnight', { when: +d });
}

chrome.alarms.onAlarm.addListener((a) => {
  if (a.name.startsWith('r:')) fire(Number(a.name.slice(2)));
  else if (a.name === 'midnight') {
    renderWallpaper();
    midnight();
  }
});

chrome.storage.onChanged.addListener((ch, area) => {
  if (area !== 'local') return;
  if (ch.reminders) schedule();
  if (ch.wall) renderWallpaper().catch((e) => console.error('wallpaper', e));
});
