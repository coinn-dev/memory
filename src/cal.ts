import { mark } from './diag';
import { useEffect, useState } from 'preact/hooks';
import type ICALNS from 'ical.js';
import { native } from './native';
import { all, colorOf, subscribe, uid, type Color, type Note, type Repeat, type Slot } from './store';
import { step } from './time';

/*
 * Calendars shown next to your notes: any iCal / webcal link (Google's "secret address",
 * iCloud public calendars, Outlook…), a Notion database, or an uploaded .ics file.
 * The list of sources syncs through the same Gist as notes (memory-calendars.json);
 * fetched events are cached on the device so the calendar opens instantly and offline.
 */

export type SourceKind = 'ics' | 'notion' | 'file' | 'google';

/** Soft highlight colours, one per calendar. */
export type Hl = 'sky' | 'sage' | 'rose' | 'sand' | 'lilac' | 'mint' | 'peach';
export const HLS: Hl[] = ['sky', 'sage', 'rose', 'sand', 'lilac', 'mint', 'peach'];

export interface CalSource {
  id: string;
  kind: SourceKind;
  name: string;
  url?: string; // ics
  token?: string; // notion integration secret
  database?: string; // notion database id or link
  dateProp?: string; // notion date property (auto-detected when empty)
  ics?: string; // uploaded file content
  color?: Hl; // soft highlight (unset: picked from the id, the same on every device)
  off?: boolean;
  updated: number;
  deleted?: boolean;
}

export interface CalEvent {
  src: string;
  uid?: string; // iCal UID / Notion page id: links notes written onto the event
  title: string;
  start: number;
  end: number; // exclusive
  allDay: boolean;
  where?: string;
  link?: string;
}

/** A calendar entry: an event from a source, or a timed note / list item. */
export interface Entry extends CalEvent {
  key: string;
  noteId?: string;
  itemId?: string;
  check?: boolean;
  /** Marked important: a red dot instead of a black one. */
  important?: boolean;
  /** Dot colour of a note entry. */
  color?: Color;
  /** Soft highlight of a calendar event. */
  hl?: Hl;
  /** Rough time of day instead of an exact time. */
  slot?: Slot;
  /** Your notes on a calendar event. */
  detail?: { noteId: string; text: string };
}

interface Cache {
  at: number;
  from: number;
  to: number;
  err?: string;
  events: CalEvent[];
}

const SRC_KEY = 'memory.calendars';
const CACHE_KEY = 'memory.calcache';
const PREF_KEY = 'memory.calprefs';
const DAY = 864e5;

/* ---------- sources (synced) ---------- */

let sources: CalSource[] = load(SRC_KEY, { sources: [] }).sources ?? [];
let cache: Record<string, Cache> = load(CACHE_KEY, {});
/** Listeners get `quiet` = true when nothing needs syncing (fetches, merges from sync, local prefs). */
const subs = new Set<(fromSync: boolean) => void>();
let version = 0;

function load<T>(k: string, d: T): T {
  try {
    return JSON.parse(localStorage.getItem(k) || '') ?? d;
  } catch {
    return d;
  }
}
function emit(fromSync = false) {
  version++;
  memo.clear();
  subs.forEach((f) => f(fromSync));
}
function saveSources() {
  localStorage.setItem(SRC_KEY, JSON.stringify({ v: 1, sources }));
}
function saveCache() {
  try {
    localStorage.setItem(CACHE_KEY, JSON.stringify(cache));
  } catch {
    // Storage full: keep only the most recent window of each source.
    for (const c of Object.values(cache)) c.events = c.events.filter((e) => e.end > Date.now() - 30 * DAY && e.start < Date.now() + 400 * DAY);
    try {
      localStorage.setItem(CACHE_KEY, JSON.stringify(cache));
    } catch {}
  }
}

/** A calendar's highlight: chosen, or derived from its id so every device agrees. */
export function hlOf(id: string): Hl {
  const s = sources.find((x) => x.id === id);
  if (s?.color && HLS.includes(s.color)) return s.color;
  let h = 0;
  for (const c of id) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return HLS[h % HLS.length];
}

export const subscribeCal = (f: (fromSync: boolean) => void) => (subs.add(f), () => void subs.delete(f));
export const rawSources = () => sources;
export const liveSources = () => sources.filter((s) => !s.deleted);
export const cacheOf = (id: string): Cache | undefined => cache[id];

export function putSource(s: CalSource) {
  const next = { ...s, updated: Math.max(Date.now(), (sources.find((x) => x.id === s.id)?.updated ?? 0) + 1) };
  sources = [...sources.filter((x) => x.id !== s.id), next];
  saveSources();
  emit();
  return next;
}

export function addSource(s: Omit<CalSource, 'id' | 'updated'>) {
  const n = putSource({ ...s, id: uid(), updated: 0 });
  refresh(n.id);
  return n;
}

export function removeSource(id: string) {
  const s = sources.find((x) => x.id === id);
  if (!s) return;
  delete cache[id];
  parsed.delete(id);
  saveCache();
  putSource({ id, kind: s.kind, name: '', updated: 0, deleted: true });
}

/** Merge sources from sync: newest `updated` wins. */
export function mergeSources(list: CalSource[]) {
  const changed = list.filter((n) => n?.id && (sources.find((x) => x.id === n.id)?.updated ?? -1) < n.updated);
  if (!changed.length) return 0;
  const ids = new Set(changed.map((c) => c.id));
  sources = [...sources.filter((x) => !ids.has(x.id)), ...changed];
  saveSources();
  emit(true);
  for (const c of changed) c.deleted ? (delete cache[c.id], parsed.delete(c.id)) : refresh(c.id);
  saveCache();
  return changed.length;
}

/* ---------- preferences (this device) ---------- */

export interface CalPrefs {
  weekStart: 0 | 1;
}
let prefs: CalPrefs = { weekStart: 1, ...load(PREF_KEY, {}) };
export const calPrefs = () => prefs;
export function setCalPrefs(p: Partial<CalPrefs>, synced = false) {
  prefs = { ...prefs, ...p };
  localStorage.setItem(PREF_KEY, JSON.stringify(prefs));
  emit(true);
  // synced with your other devices (sync.ts → memory-settings.json); not when the change came from sync
  if (!synced) import('./settings').then(({ setSettings }) => setSettings({ aiAt: Date.now() }));
}

/* ---------- HTTP (native requests skip CORS inside the APK) ---------- */

interface Res {
  status: number;
  text: string;
}

async function http(url: string, init: { method?: string; headers?: Record<string, string>; body?: unknown } = {}): Promise<Res> {
  if (native) {
    const { CapacitorHttp } = await import('@capacitor/core');
    const r = await CapacitorHttp.request({
      url,
      method: init.method ?? 'GET',
      headers: init.headers,
      data: init.body,
      responseType: 'text',
      connectTimeout: 15000,
      readTimeout: 30000,
    });
    return { status: r.status, text: typeof r.data === 'string' ? r.data : JSON.stringify(r.data) };
  }
  try {
    const r = await fetch(url, {
      method: init.method ?? 'GET',
      headers: init.headers,
      body: init.body == null ? undefined : JSON.stringify(init.body),
      cache: 'no-store',
    });
    return { status: r.status, text: await r.text() };
  } catch {
    throw new Error('Blocked by the browser here. It works in the phone and PC apps.');
  }
}

/* ---------- iCal ---------- */

// ical.js is ~30 KB gzipped: load it only once a calendar needs parsing.
type IEvent = InstanceType<typeof ICALNS.Event>;
let ICAL: typeof ICALNS | undefined;
const icalReady = async () => (ICAL ??= (await import('ical.js')).default);

const parsed = new Map<string, IEvent[]>();

/** Parse an .ics file into events, with recurrence exceptions attached to their series. */
export async function parseIcs(text: string): Promise<IEvent[]> {
  const ICAL = await icalReady();
  const root = new ICAL.Component(ICAL.parse(text));
  for (const tz of root.getAllSubcomponents('vtimezone')) {
    try {
      ICAL.TimezoneService.register(tz);
    } catch {}
  }
  const masters = new Map<string, IEvent>();
  const loose: IEvent[] = [];
  const exceptions: IEvent[] = [];
  for (const ve of root.getAllSubcomponents('vevent')) {
    const ev = new ICAL.Event(ve);
    if (ev.isRecurrenceException()) exceptions.push(ev);
    else if (ev.uid && !masters.has(ev.uid)) masters.set(ev.uid, ev);
    else loose.push(ev);
  }
  for (const ex of exceptions) {
    const m = masters.get(ex.uid);
    if (m) m.relateException(ex);
    else loose.push(ex);
  }
  return [...masters.values(), ...loose];
}

const cancelled = (c: IEvent['component']) => String(c.getFirstPropertyValue('status') ?? '').toUpperCase() === 'CANCELLED';

/** Occurrences overlapping [from, to). */
export function expandIcs(events: IEvent[], src: string, from: number, to: number): CalEvent[] {
  const out: CalEvent[] = [];
  const mk = (e: IEvent, s: IEvent['startDate'], end: IEvent['startDate']) => {
    const start = +s.toJSDate();
    let stop = +end.toJSDate();
    if (!(stop > start)) stop = start + (s.isDate ? DAY : 0);
    if (stop > from && start < to && !cancelled(e.component))
      out.push({
        src,
        ...(e.uid && { uid: e.uid }),
        title: e.summary || 'Busy',
        start,
        end: stop,
        allDay: s.isDate,
        ...(e.location && { where: String(e.location) }),
      });
  };
  for (const e of events) {
    try {
      if (!e.startDate) continue;
      if (!e.isRecurring()) {
        mk(e, e.startDate, e.endDate);
        continue;
      }
      const it = e.iterator();
      for (let next = it.next(), n = 0; next && n < 20000; next = it.next(), n++) {
        if (+next.toJSDate() >= to) break;
        const d = e.getOccurrenceDetails(next);
        mk(d.item, d.startDate, d.endDate);
      }
    } catch {}
  }
  return out;
}

/* ---------- Notion ---------- */

const NOTION = 'https://api.notion.com/v1';

/** Accepts a raw id or any notion.so link to the database. */
export function notionId(s = ''): string {
  const path = s.split(/[?#]/)[0].replace(/-/g, '');
  const m = path.match(/[0-9a-f]{32}/gi);
  return m ? m[m.length - 1].toLowerCase() : s.trim();
}

async function notion(s: CalSource, from: number, to: number): Promise<CalEvent[]> {
  const db = notionId(s.database);
  const headers = { Authorization: `Bearer ${s.token}`, 'Notion-Version': '2022-06-28', 'Content-Type': 'application/json' };
  const fail = (r: Res) => {
    let m = `Notion ${r.status}`;
    try {
      m = JSON.parse(r.text).message ?? m;
    } catch {}
    if (r.status === 404) m = 'Database not found. In Notion, open the database → ••• → Connections → add your integration.';
    if (r.status === 401) m = 'Notion secret rejected.';
    throw new Error(m);
  };
  const meta = await http(`${NOTION}/databases/${db}`, { headers });
  if (meta.status !== 200) fail(meta);
  const props: Record<string, { type: string }> = JSON.parse(meta.text).properties ?? {};
  const names = Object.keys(props);
  const titleProp = names.find((k) => props[k].type === 'title');
  const dateProp = s.dateProp && props[s.dateProp] ? s.dateProp : names.find((k) => props[k].type === 'date');
  if (!dateProp) throw new Error('This database has no Date property.');

  const iso = (t: number) => new Date(t).toISOString().slice(0, 10);
  const out: CalEvent[] = [];
  let cursor: string | undefined;
  for (let page = 0; page < 60; page++) {
    const r = await http(`${NOTION}/databases/${db}/query`, {
      method: 'POST',
      headers,
      body: {
        page_size: 100,
        ...(cursor && { start_cursor: cursor }),
        filter: { and: [{ property: dateProp, date: { on_or_after: iso(from) } }, { property: dateProp, date: { before: iso(to) } }] },
      },
    });
    if (r.status !== 200) fail(r);
    const j = JSON.parse(r.text);
    for (const p of j.results ?? []) {
      const d = p.properties?.[dateProp]?.date;
      if (!d?.start) continue;
      const allDay = d.start.length <= 10;
      const at = (x: string) => (x.length <= 10 ? +new Date(x + 'T00:00') : +new Date(x));
      const start = at(d.start);
      const end = d.end ? at(d.end) + (allDay ? DAY : 0) : start + (allDay ? DAY : 36e5);
      const title = (titleProp ? p.properties[titleProp]?.title : [])?.map((t: any) => t.plain_text).join('') || 'Untitled';
      out.push({ src: s.id, uid: p.id, title, start, end, allDay, ...(p.url && { link: p.url }) });
    }
    if (!j.has_more) break;
    cursor = j.next_cursor;
  }
  return out;
}

/* ---------- fetching ---------- */

/** Events are fetched and kept through the end of this year (at least a year and a half ahead). */
const UNTIL_YEAR = 2030;
const windowNow = () => {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  return { from: +d - 183 * DAY, to: Math.max(+new Date(UNTIL_YEAR + 1, 0, 1), +d + 550 * DAY) };
};

const inflight = new Map<string, Promise<void>>();

export function refresh(id?: string): Promise<void> {
  const list = liveSources().filter((s) => !s.off && (!id || s.id === id));
  return Promise.all(list.map((s) => (inflight.has(s.id) ? inflight.get(s.id)! : fetchOne(s)))).then(() => {});
}

function fetchOne(s: CalSource): Promise<void> {
  const p = (async () => {
    const { from, to } = windowNow();
    try {
      let events: CalEvent[];
      if (s.kind === 'notion') events = await notion(s, from, to);
      else if (s.kind === 'google') events = await (await import('./gcal')).fetchGoogle(s, from, to);
      else {
        let text = s.ics ?? '';
        if (s.kind === 'ics') {
          const url = (s.url ?? '').trim().replace(/^webcal:/i, 'https:');
          mark('calendar: downloading');
          const r = await http(url);
          mark(`calendar: got ${r.status}, ${Math.round(r.text.length / 1024)} KB`);
          if (r.status === 404 && /calendar\.google\.com/i.test(url) && /\/public\//i.test(url))
            throw new Error('That\'s Google\'s public address, which only works for public calendars. In Google Calendar: Settings → your calendar → Integrate calendar → copy "Secret address in iCal format".');
          if (r.status !== 200) throw new Error(r.status === 404 ? 'Link not found (404)' : `Couldn't load (${r.status})`);
          text = r.text;
        }
        if (!/BEGIN:VCALENDAR/i.test(text)) throw new Error("That isn't a calendar (.ics) link.");
        const evs = await parseIcs(text);
        mark(`calendar: read ${evs.length} events`);
        parsed.set(s.id, evs);
        events = expandIcs(evs, s.id, from, to);
        mark(`calendar: ${events.length} dates`);
      }
      cache[s.id] = { at: Date.now(), from, to, events };
    } catch (e: any) {
      cache[s.id] = { ...(cache[s.id] ?? { from: 0, to: 0, events: [] }), at: Date.now(), err: e.message || String(e) };
    }
    saveCache();
    emit(true); // fetched data only: nothing to sync
  })().finally(() => inflight.delete(s.id));
  inflight.set(s.id, p);
  return p;
}

/** Background refresh: on start, when the app comes back, and every 15 minutes while visible. */
export function startCalendars() {
  const stale = () => liveSources().some((s) => !s.off && Date.now() - (cache[s.id]?.at ?? 0) > 10 * 60e3);
  setTimeout(() => refresh(), 800);
  document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && stale() && refresh());
  setInterval(() => document.visibilityState === 'visible' && refresh(), 15 * 60e3);
}

/* ---------- entries for a range ---------- */

const memo = new Map<string, Entry[]>();

function sourceEvents(from: number, to: number): CalEvent[] {
  const out: CalEvent[] = [];
  for (const s of liveSources()) {
    if (s.off) continue;
    const c = cache[s.id];
    const evs = parsed.get(s.id);
    if (c && c.from <= from && c.to >= to) out.push(...c.events.filter((e) => e.end > from && e.start < to));
    else if (evs) out.push(...expandIcs(evs, s.id, from, to));
    else if (s.kind === 'file' && s.ics && !c) {
      // Synced from another device and not parsed here yet.
      parseIcs(s.ics).then((p) => (parsed.set(s.id, p), emit(true)), () => {});
    } else if (c) out.push(...c.events.filter((e) => e.end > from && e.start < to));
  }
  return out;
}

function noteEntries(notes: Note[], from: number, to: number): Entry[] {
  const out: Entry[] = [];
  const add = (due: number, repeat: Repeat | undefined, e: Omit<Entry, 'start' | 'end' | 'key'>, key: string) => {
    let t = due;
    for (let n = 0; t < to && n < 2000; n++) {
      if (t >= from) out.push({ ...e, start: t, end: t, key: `${key}:${t}` });
      if (!repeat) break;
      t = step(t, repeat);
    }
  };
  for (const n of notes) {
    const title = n.title || 'Untitled';
    const color = colorOf(n);
    const important = color === 'red';
    if (n.due) add(n.due, n.repeat, { src: 'memory', title, allDay: false, noteId: n.id, important, color, slot: n.slot }, n.id);
    for (const it of n.items)
      if (it.due && (!it.done || !it.repeat))
        add(it.due, it.repeat, { src: 'memory', title: it.text || '…', where: title, allDay: false, noteId: n.id, itemId: it.id, check: n.type === 'check' && !it.done, important, color, slot: it.slot }, it.id);
  }
  return out;
}

/** Key that ties a note to one occurrence of a calendar event. */
export const eventKey = (src: string, uid: string | undefined, title: string, start: number) => `${src}|${uid || title}|${start}`;

/** Notes written onto events, by event key. */
function details(notes: Note[]): Map<string, Note> {
  const m = new Map<string, Note>();
  for (const n of notes) if (n.event) m.set(eventKey(n.event.src, n.event.uid, n.event.title, n.event.start), n);
  return m;
}

/** First line of a note's text, for showing under an event. */
export function gist(n: Note): string {
  const t = n.type === 'note' ? n.body : n.items.filter((i) => !i.done && i.text.trim()).map((i) => i.text).join(' · ');
  return t.trim().split('\n')[0] || n.title;
}

/** Everything in [from, to), sorted: all-day first, then by time. */
export function entries(from: number, to: number): Entry[] {
  const k = `${from}:${to}`;
  let v = memo.get(k);
  if (!v) {
    const notes = all();
    const det = details(notes);
    const evs = sourceEvents(from, to).map((e, i): Entry => {
      const d = det.get(eventKey(e.src, e.uid, e.title, e.start));
      return { ...e, key: `${e.src}:${e.start}:${i}`, hl: hlOf(e.src), ...(d && { detail: { noteId: d.id, text: gist(d) } }) };
    });
    v = [...noteEntries(notes, from, to), ...evs].sort(
      (a, b) => +b.allDay - +a.allDay || a.start - b.start || a.title.localeCompare(b.title),
    );
    memo.set(k, v);
  }
  return v;
}

/** An event from the person's Google Calendar (the assistant can change those). */
export const isGoogle = (id: string) => sources.find((s) => s.id === id)?.kind === 'google';
export const googleSource = () => liveSources().find((s) => s.kind === 'google');

export const sourceName = (id: string) => (id === 'memory' ? 'Memory' : (sources.find((s) => s.id === id)?.name ?? ''));

/** Upcoming source events as text for the AI (titles + local times). */
export function eventsText(days = 30): string {
  // `event:` keys let the AI write notes onto an event (create_note with event).
  const now = Date.now();
  return sourceEvents(now - DAY, now + days * DAY)
    .sort((a, b) => a.start - b.start)
    .slice(0, 150)
    .map((e) => {
      const d = new Date(e.start);
      const when = e.allDay
        ? d.toLocaleDateString('en-CA') + ' all day'
        : d.toLocaleDateString('en-CA') + ' ' + d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
      const end = e.allDay ? '' : '–' + new Date(e.end).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
      return `- ${when}${end} ${e.title}${e.where ? ` @ ${e.where}` : ''} (${sourceName(e.src)}) [event:${eventKey(e.src, e.uid, e.title, e.start)}]${isGoogle(e.src) && e.uid ? ` [gcal:${e.uid}]` : ''}`;
    })
    .join('\n');
}

/** Re-render when calendars or notes change. */
export function useCalendar(): number {
  const [, set] = useState(0);
  const seen = version;
  useEffect(() => {
    const f = () => set((v) => v + 1);
    if (version !== seen) f();
    return subscribeCal(f);
  }, []);
  return version;
}

// Note edits change entries too.
subscribe(() => memo.clear());
