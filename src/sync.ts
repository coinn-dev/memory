import { get, merge, raw, subscribe, uid, type Note } from './store';
import { setSettings, settings } from './settings';
import { calPrefs, mergeSources, rawSources, setCalPrefs, subscribeCal, type CalSource } from './cal';
import * as drive from './drive';
import { mark } from './diag';

/*
 * Sync. Every device keeps the whole collection and merges per note by `updated`; deletions are
 * tombstones, so nothing is ever lost by a merge. Where the notes live:
 *
 *  - Google (the normal way): a hidden app folder in your own Google Drive. One tap to sign in.
 *  - GitHub Gist (advanced, the older way): still works, and both can run at once.
 *
 * Safety rules, same on the PC:
 *  - Two devices changed the same note before syncing → the newer one wins and the other is kept as a
 *    "(conflict copy)" note, so no words disappear.
 *  - Edited on one device, deleted on another → the edit wins.
 *  - A day's snapshot of everything goes to Drive (last 30 days kept) and can be restored from Settings.
 */

const FILE = 'memory-notes.json';
const CAL_FILE = 'memory-calendars.json'; // calendar sources, same merge rules as notes
const SET_FILE = 'memory-settings.json'; // preferences: Gemini key + model, theme, week start, so a new device has them too
const BACKUP = 'backup-'; // backup-YYYY-MM-DD.json
const KEEP_BACKUPS = 30;

let running: Promise<void> | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;

export function syncNow(): Promise<void> {
  return (running ??= run().finally(() => (running = null)));
}

export const syncOn = () => settings().google || !!settings().ghToken;

async function run() {
  if (!syncOn() || !navigator.onLine) return;
  const start = Date.now();
  const errors: string[] = [];
  mark('sync: start');
  if (settings().google)
    try {
      await driveRound();
    } catch (e: any) {
      errors.push(e.message || String(e));
    }
  if (settings().ghToken)
    try {
      await gistRound();
    } catch (e: any) {
      errors.push(e.message || String(e));
    }
  mark('sync: ' + (errors.length ? 'failed' : 'done'));
  setSettings(errors.length ? { syncError: errors.join(' · ') } : { lastSync: start, syncError: '' });
}

/* ---------- merging ---------- */

const same = (a: Note, b: Note) => JSON.stringify({ ...a, updated: 0 }) === JSON.stringify({ ...b, updated: 0 });

/** Brings remote notes in without losing anything changed here since the last sync. */
export function reconcile(remote: Note[]) {
  const base = settings().lastSync;
  const keep: Note[] = [];
  for (const r of remote) {
    const l = r?.id ? get(r.id) : undefined;
    if (!l || r.updated <= l.updated || l.updated <= base || same(l, r)) continue;
    // both sides changed this note since we last synced
    if (r.deleted && !l.deleted) keep.push({ ...l, updated: r.updated + 1 }); // an edit beats a delete
    else if (!r.deleted && !l.deleted)
      keep.push({ ...l, id: uid(), title: (l.title || 'Untitled') + ' (conflict copy)', updated: Date.now(), event: undefined });
  }
  merge(remote.filter((r) => !keep.some((k) => k.id === r.id)));
  if (keep.length) merge(keep, false); // local change: goes up on the next round
}

const stale = <T extends { id: string; updated: number }>(local: T[], rem: T[]) => {
  const m = new Map(rem.map((n) => [n.id, n.updated]));
  return local.some((n) => (m.get(n.id) ?? -1) < n.updated);
};

const json = (t: string) => {
  try {
    return JSON.parse(t || '{}');
  } catch {
    return {};
  }
};

/* ---------- Google Drive ---------- */

/** Reads every copy of a file (two devices may have created it at the same moment), newest data wins per id. */
async function readAll(name: string) {
  const files = await drive.list(name);
  const docs = await Promise.all(files.map(async (f) => json(await drive.read(f.id))));
  return { files, docs };
}

/** Writes one copy, then clears out any duplicates (their contents were already merged in). */
async function writeOne(name: string, files: drive.DriveFile[], text: string) {
  if (files.length) await drive.update(files[0].id, text);
  else await drive.create(name, text);
  for (const f of files.slice(1)) await drive.remove(f.id).catch(() => {});
}

async function driveRound() {
  // notes
  const n = await readAll(FILE);
  const remote: Note[] = n.docs.flatMap((d) => d.notes ?? []);
  reconcile(remote);
  if (!n.files.length || n.files.length > 1 || stale(raw(), remote)) await writeOne(FILE, n.files, JSON.stringify({ v: 1, notes: raw() }));

  // calendar sources
  const c = await readAll(CAL_FILE);
  const remoteCal: CalSource[] = c.docs.flatMap((d) => d.sources ?? []);
  mergeSources(remoteCal);
  if (rawSources().length && (!c.files.length || c.files.length > 1 || stale(rawSources(), remoteCal)))
    await writeOne(CAL_FILE, c.files, JSON.stringify({ v: 1, sources: rawSources() }));

  // the assistant's key, so signing in on a new device brings it along
  const st = await readAll(SET_FILE);
  const rs = st.docs.reduce((a, d) => ((d.at ?? 0) > (a.at ?? 0) ? d : a), {} as any);
  const s = settings();
  const mine = s.aiAt || (s.geminiKey ? 1 : 0); // a key set before sync existed still counts
  if ((rs.at ?? 0) > mine) {
    const t = ['system', 'light', 'dark'].includes(rs.theme) ? rs.theme : s.theme;
    setSettings({ geminiKey: rs.geminiKey ?? '', model: rs.model || s.model, theme: t, ...(typeof rs.calStyle === 'string' && { calStyle: rs.calStyle }), ...(typeof rs.accent === 'string' && { accent: rs.accent }), ...(typeof rs.vaultSalt === 'string' && rs.vaultSalt && { vaultSalt: rs.vaultSalt, vaultCheck: rs.vaultCheck ?? '' }), aiAt: rs.at });
    if (rs.weekStart === 0 || rs.weekStart === 1) setCalPrefs({ weekStart: rs.weekStart }, true);
  } else if (mine > (rs.at ?? 0) || st.files.length > 1)
    await writeOne(SET_FILE, st.files, JSON.stringify({ v: 1, at: mine, geminiKey: s.geminiKey, model: s.model, theme: s.theme, weekStart: calPrefs().weekStart, calStyle: s.calStyle, accent: s.accent, vaultSalt: s.vaultSalt, vaultCheck: s.vaultCheck }));

  await dailyBackup();
}

const today = () => {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
};

async function dailyBackup() {
  const day = today();
  if (settings().backupDay === day) return;
  const all = await drive.list(BACKUP + '*');
  if (!all.some((f) => f.name === `${BACKUP}${day}.json`)) {
    await drive.create(`${BACKUP}${day}.json`, JSON.stringify({ v: 1, at: Date.now(), notes: raw(), sources: rawSources() }));
    all.push({ id: '', name: `${BACKUP}${day}.json` });
  }
  const old = all.filter((f) => f.id).sort((a, b) => b.name.localeCompare(a.name)).slice(KEEP_BACKUPS);
  for (const f of old) await drive.remove(f.id).catch(() => {});
  setSettings({ backupDay: day });
}

/** Daily snapshots in Drive, newest first: { id, day }. */
export async function backups() {
  return (await drive.list(BACKUP + '*'))
    .map((f) => ({ id: f.id, day: f.name.slice(BACKUP.length, -5) }))
    .filter((b) => /^\d{4}-\d{2}-\d{2}$/.test(b.day))
    .sort((a, b) => b.day.localeCompare(a.day));
}

/**
 * Brings back everything from a snapshot that's missing or deleted now. Notes you've changed since are
 * left as they are. Returns how many came back.
 */
export async function restore(id: string): Promise<number> {
  const doc = json(await drive.read(id));
  const back = (doc.notes ?? []).filter((n: Note) => n?.id && !n.deleted && (!get(n.id) || get(n.id)!.deleted)).map((n: Note) => ({ ...n, updated: Date.now() }));
  if (back.length) merge(back, false);
  return back.length;
}

/* ---------- GitHub Gist (advanced) ---------- */

const API = 'https://api.github.com';
const DESC = 'Memory notes sync';

async function gh(path: string, init: RequestInit = {}) {
  const r = await fetch(API + path, {
    ...init,
    cache: 'no-store',
    headers: {
      Authorization: `Bearer ${settings().ghToken}`,
      Accept: 'application/vnd.github+json',
      ...(init.body ? { 'content-type': 'application/json' } : {}),
    },
  });
  if (!r.ok) {
    const e = new Error(r.status === 401 ? 'GitHub token rejected' : `GitHub ${r.status}`);
    (e as any).status = r.status;
    throw e;
  }
  return r.json();
}

async function findGist(): Promise<any | null> {
  const { gistId } = settings();
  if (gistId) {
    try {
      return await gh(`/gists/${gistId}`);
    } catch (e: any) {
      if (e.status !== 404) throw e;
    }
  }
  for (let page = 1; page <= 5; page++) {
    const list: any[] = await gh(`/gists?per_page=100&page=${page}`);
    const g = list.find((x) => x.description === DESC && x.files?.[FILE]);
    if (g) return gh(`/gists/${g.id}`);
    if (list.length < 100) break;
  }
  return null;
}

async function gistRound() {
  const gist = await findGist();
  const read = async (name: string) => {
    const f = gist?.files?.[name];
    if (!f) return '';
    return f.truncated ? await (await fetch(f.raw_url, { cache: 'no-store' })).text() : f.content;
  };
  const remote: Note[] = json(await read(FILE)).notes ?? [];
  const remoteCal: CalSource[] = json(await read(CAL_FILE)).sources ?? [];
  reconcile(remote);
  mergeSources(remoteCal);

  const files: Record<string, { content: string }> = {};
  if (!gist || stale(raw(), remote)) files[FILE] = { content: JSON.stringify({ v: 1, notes: raw() }) };
  if (rawSources().length && (!gist?.files?.[CAL_FILE] || stale(rawSources(), remoteCal)))
    files[CAL_FILE] = { content: JSON.stringify({ v: 1, sources: rawSources() }) };
  let id = gist?.id;
  if (!gist) {
    id = (await gh('/gists', { method: 'POST', body: JSON.stringify({ description: DESC, public: false, files }) })).id;
  } else if (Object.keys(files).length) {
    await gh(`/gists/${id}`, { method: 'PATCH', body: JSON.stringify({ files }) });
  }
  setSettings({ gistId: id });
}

/* ---------- Google account ---------- */

export async function googleSignIn() {
  const email = await drive.signIn();
  setSettings({ google: true, googleEmail: email, syncError: '', backupDay: '' });
  syncNow(); // in the background: signing in is done once Google said yes
}

export async function googleSignOut() {
  await drive.signOut();
  setSettings({ google: false, googleEmail: '', syncError: '' });
}

/** Auto-sync: on start, when back online, shortly after edits, and every 2 min while visible. */
export function startSync() {
  const soon = (ms: number) => {
    clearTimeout(timer);
    timer = setTimeout(syncNow, ms);
  };
  subscribe((fromSync) => !fromSync && soon(3000));
  subscribeCal((fromSync) => !fromSync && soon(3000));
  addEventListener('online', () => soon(500));
  document.addEventListener('visibilitychange', () => (document.visibilityState === 'visible' ? soon(300) : syncNow()));
  setInterval(() => document.visibilityState === 'visible' && syncNow(), 120e3);
  soon(300);
}
