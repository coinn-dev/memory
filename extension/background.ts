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

async function renderWallpaper(force = false) {
  if (!chrome.wallpaper) return; // ChromeOS only
  const { wall, wallKey } = (await store.get(['wall', 'wallKey'])) as { wall?: Wall; wallKey?: string };
  if (!wall?.on) return;
  const now = Date.now();
  const key = [new Date(now).toDateString(), JSON.stringify(wall.entries), JSON.stringify(wall.marks), wall.style, wall.weekStart, wall.W, wall.H, wall.dark].join('|');
  if (!force && key === wallKey) return;
  const cv = drawWallpaper(wall, now);
  const blob = await cv.convertToBlob({ type: 'image/png' });
  await chrome.wallpaper.setWallpaper({ data: await blob.arrayBuffer(), layout: 'STRETCH', filename: 'memory-wallpaper' });
  await store.set({ wallKey: key });
}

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
