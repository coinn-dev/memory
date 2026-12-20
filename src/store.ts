import { useEffect, useState } from 'preact/hooks';
import { nextAfter } from './time';

export type ListType = 'note' | 'check' | 'bullet' | 'number';
export type Repeat = '' | 'day' | 'week' | 'month';
/** A rough time of day instead of an exact time (the due keeps a representative hour for sorting and reminders). */
export type Slot = 'morning' | 'afternoon' | 'evening';
export const SLOT_HOUR: Record<Slot, number> = { morning: 9, afternoon: 14, evening: 19 };
/** Dot colours. `ink` is the default; `red` is the same as important. */
export type Color = 'ink' | 'red' | 'indigo' | 'gold' | 'green' | 'teal' | 'plum';
export const COLORS: Color[] = ['ink', 'red', 'indigo', 'gold', 'green', 'teal', 'plum'];
export const COLOR_NAME: Record<Color, string> = { ink: 'Ink', red: 'Red', indigo: 'Indigo', gold: 'Gold', green: 'Green', teal: 'Teal', plum: 'Plum' };

/** A note written onto a calendar event (that event's details). */
export interface EventLink {
  src: string;
  uid: string;
  start: number;
  title: string;
}

export interface Item {
  id: string;
  text: string;
  done?: boolean;
  due?: number;
  repeat?: Repeat;
  slot?: Slot;
  /** Repeating items: times done in a row on time, and when last done. */
  streak?: number;
  lastDone?: number;
  /** What the task needs: directions, a website, a phone number… (added by you or the assistant). */
  links?: Link[];
  /** Remind this many minutes before (travel time, getting ready). */
  lead?: number;
}

export interface Link {
  label: string;
  url: string;
}

export interface Note {
  id: string;
  title: string;
  type: ListType;
  body: string;
  items: Item[];
  pinned?: boolean;
  important?: boolean; // red dot on the calendar and wallpaper
  color?: Color; // dot colour (unset: ink, or red when important)
  spare?: boolean; // on the "Spare" list: someday notes with no date needed
  event?: EventLink; // details for a calendar event
  due?: number;
  repeat?: Repeat;
  slot?: Slot;
  links?: Link[];
  lead?: number;
  created: number;
  updated: number;
  deleted?: boolean; // tombstone, kept so deletions sync
  /** A private note: stored and synced encrypted (`sealed`), shown only while private notes are unlocked. */
  vault?: boolean;
  sealed?: string;
}

/** The dot colour a note shows with. */
export const colorOf = (n: Pick<Note, 'color' | 'important'>): Color => n.color ?? (n.important ? 'red' : 'ink');

/** "Morning" etc., for a slot. */
export const slotLabel = (s: Slot) => s[0].toUpperCase() + s.slice(1);

/** Same day at the slot's hour. */
export const atSlot = (t: number, s: Slot) => new Date(t).setHours(SLOT_HOUR[s], 0, 0, 0);

export const uid = () =>
  crypto.randomUUID?.() ?? Date.now().toString(36) + Math.random().toString(36).slice(2);

/* ---------- raw IndexedDB, no library ---------- */

let dbp: Promise<IDBDatabase> | undefined;
function idb() {
  return (dbp ??= new Promise((res, rej) => {
    const r = indexedDB.open('memory', 1);
    r.onupgradeneeded = () => r.result.createObjectStore('notes', { keyPath: 'id' });
    r.onsuccess = () => res(r.result);
    r.onerror = () => rej(r.error);
  }));
}
async function write(list: Note[]) {
  const t = (await idb()).transaction('notes', 'readwrite');
  const s = t.objectStore('notes');
  for (const n of list) s.put(n);
  t.commit?.(); // commit now, so a write survives the app being closed right after
}

/* ---------- in-memory store + subscriptions ---------- */

const notes = new Map<string, Note>();
type Listener = (fromSync: boolean) => void;
const subs = new Set<Listener>();
let cache: Note[] | null = null;
let version = 0;

function emit(fromSync = false) {
  cache = null;
  version++;
  subs.forEach((f) => f(fromSync));
}

export const ready: Promise<void> = idb().then(
  (db) =>
    new Promise((res) => {
      const r = db.transaction('notes').objectStore('notes').getAll();
      r.onsuccess = () => {
        for (const n of r.result as Note[]) notes.set(n.id, n);
        emit();
        res();
      };
      r.onerror = () => res();
    }),
);

export const subscribe = (f: Listener) => (subs.add(f), () => void subs.delete(f));

/*
 * Private notes. `notes` only ever holds them encrypted, so storage, sync, backups and exports never see
 * their contents. While they're unlocked (vault.ts), their readable copies live in `open`, in memory only.
 * They're left out of all(): Home, the calendar, search, reminders, the widget, the wallpaper and the
 * assistant never show them.
 */
const open = new Map<string, Note>();
interface Sealer {
  seal(n: Note): Promise<Note>;
  unseal(n: Note): Promise<Note>;
}
let sealer: Sealer | null = null;

/** Private notes unlocked: decrypt them all. Locked (null): forget the readable copies. */
export async function setSealer(s: Sealer | null) {
  sealer = s;
  open.clear();
  if (s) for (const n of notes.values()) if (n.vault && n.sealed && !n.deleted) open.set(n.id, await s.unseal(n).catch(() => n));
  emit();
}
export const privateUnlocked = () => !!sealer;

/** Unlocked private notes, newest first. */
export function privateNotes(): Note[] {
  return [...open.values()].filter((n) => !n.deleted).sort((a, b) => +!!b.pinned - +!!a.pinned || b.updated - a.updated);
}
export const privateCount = () => [...notes.values()].filter((n) => n.vault && !n.deleted).length;

/** Live (non-deleted) notes, pinned first, then most recently edited. Private notes aren't included. */
export function all(): Note[] {
  return (cache ??= [...notes.values()]
    .filter((n) => !n.deleted && !n.vault)
    .sort((a, b) => +!!b.pinned - +!!a.pinned || b.updated - a.updated));
}
/** Everything as stored (private notes encrypted): what sync and backups save. */
export const raw = () => [...notes.values()];
export const get = (id: string) => open.get(id) ?? notes.get(id);

export function put(n: Note) {
  const next: Note = { ...n, updated: Date.now() };
  if (next.vault && !next.deleted) {
    // private: keep the readable copy in memory, store only the encrypted one
    if (!sealer) return n; // locked: private notes can't be changed until they're unlocked again
    open.set(n.id, next);
    const s = sealer;
    s.seal(next).then((sealed) => {
      if (open.get(n.id) !== next) return; // a newer edit is on its way
      notes.set(n.id, sealed);
      write([sealed]);
      emit();
    });
    emit();
    return next;
  }
  if (next.deleted && next.vault) Object.assign(next, { title: '', body: '', items: [], sealed: undefined });
  open.delete(n.id);
  delete next.sealed;
  notes.set(n.id, next);
  write([next]);
  emit();
  return next;
}

/** Merge notes from sync/import: newest `updated` wins. Returns how many changed. */
export function merge(list: Note[], fromSync = true) {
  const changed = list.filter((n) => n?.id && (notes.get(n.id)?.updated ?? -1) < n.updated);
  if (!changed.length) return 0;
  for (const n of changed) notes.set(n.id, n);
  write(changed);
  // private notes from another device: readable here too while unlocked
  const s = sealer;
  if (s)
    for (const n of changed)
      if (n.vault && n.sealed && !n.deleted) s.unseal(n).then((o) => (open.set(n.id, o), emit(fromSync)), () => {});
      else open.delete(n.id);
  emit(fromSync);
  return changed.length;
}

export function create(type: ListType = 'note', title = ''): Note {
  const now = Date.now();
  const items = type === 'note' ? [] : [{ id: uid(), text: '' }];
  return put({ id: uid(), title, type, body: '', items, created: now, updated: now });
}

export function remove(id: string) {
  const n = get(id);
  if (n) put({ ...n, deleted: true, title: '', body: '', items: [], due: undefined, event: undefined, spare: undefined });
}

/** Patch that switches list type, converting content (text ⇄ list). */
export function convertType(n: Pick<Note, 'type' | 'body' | 'items'>, t: ListType): Partial<Note> {
  if (t === n.type) return {};
  const patch: Partial<Note> = { type: t };
  if (t === 'note' && !n.body.trim() && n.items.length) {
    patch.body = n.items.map((i) => i.text).filter(Boolean).join('\n');
    patch.items = [];
  } else if (t !== 'note' && !n.items.length) {
    const lines = n.body.split('\n').map((l) => l.replace(/^\s*([-*•]|\d+[.)]|\[[ x]\])\s*/i, '').trim()).filter(Boolean);
    patch.items = (lines.length ? lines : ['']).map((text) => ({ id: uid(), text }));
    patch.body = '';
  }
  return patch;
}

export function isEmpty(n: Note) {
  return !n.title.trim() && !n.body.trim() && !n.items.some((i) => i.text.trim());
}

/**
 * Ticking off a repeating item: it moves to its next time, and the streak grows if it was done
 * before the following one was due (a missed day/week/month starts it again).
 */
export function rollRepeat(i: Item): Partial<Item> {
  const now = Date.now();
  const next = nextAfter(i.due!, i.repeat!, now);
  const prevDue = i.due!;
  // kept up = done before the following occurrence came round (plus half a day's grace)
  const skipped = now > nextAfter(prevDue, i.repeat!, prevDue) + 864e5 / 2;
  return { due: next, streak: skipped ? 1 : (i.streak ?? 0) + 1, lastDone: now };
}

/** Check/uncheck an item. Repeating items roll forward instead of staying done. */
export function toggleItem(noteId: string, itemId: string) {
  const n = get(noteId);
  if (!n) return;
  put({
    ...n,
    items: n.items.map((i) =>
      i.id !== itemId
        ? i
        : i.repeat && i.due && !i.done
          ? { ...i, ...rollRepeat(i) }
          : { ...i, done: !i.done },
    ),
  });
}

export function useNotes(): Note[] {
  const [, set] = useState(0);
  const seen = version;
  useEffect(() => {
    const f = () => set((v) => v + 1);
    if (version !== seen) f(); // changed between render and subscribe (e.g. editor flushed on unmount)
    return subscribe(f);
  }, []);
  return all();
}
