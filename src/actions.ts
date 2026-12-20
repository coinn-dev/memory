import { atSlot, COLORS, convertType, get, put, remove, uid, type Color, type Item, type ListType, type Note, type Repeat, type Slot } from './store';
import { ABOUT_ID, notesToText } from './gemini';

/** Note state before the AI first touched it in a turn (null = it didn't exist). */
export type Undo = Record<string, Note | null>;

const TYPES = ['note', 'check', 'bullet', 'number'];

function parseDue(s: unknown): number | undefined {
  if (s == null || s === '') return undefined;
  const m = /^(\d{4})-(\d\d)-(\d\d)(?:[T ](\d\d?):(\d\d))?/.exec(String(s).trim());
  if (!m) throw new Error(`Bad time "${s}", use YYYY-MM-DDTHH:MM`);
  return +new Date(+m[1], +m[2] - 1, +m[3], m[4] ? +m[4] : 9, m[5] ? +m[5] : 0);
}
const parseRepeat = (r: unknown): Repeat => (r === 'day' || r === 'week' || r === 'month' ? r : '');
const SLOTS = ['morning', 'afternoon', 'evening'];

/** Apply the due/repeat/slot fields of `a` (if present) to `o`. A slot keeps the day and uses the slot's hour. */
function timing<T extends { due?: number; repeat?: Repeat; slot?: Slot }>(o: T, a: any): T {
  if ('due' in a) o.due = parseDue(a.due);
  if ('repeat' in a) o.repeat = parseRepeat(a.repeat);
  if ('slot' in a || 'due' in a) {
    const sl = SLOTS.includes(a.slot) ? (a.slot as Slot) : 'slot' in a ? undefined : o.slot;
    if (sl && o.due) (o.slot = sl), (o.due = atSlot(o.due, sl));
    else delete o.slot;
  }
  if (!o.due) delete o.due, delete o.repeat, delete o.slot;
  else if (!o.repeat) delete o.repeat;
  return o;
}

/** links + leave_minutes of `a` onto a note or item. */
function needs<T extends { links?: { label: string; url: string }[]; lead?: number }>(o: T, a: any): T {
  if (Array.isArray(a.links)) {
    const ok = a.links
      .map((l: any) => ({ label: String(l?.label ?? '').trim().slice(0, 30), url: String(l?.url ?? '').trim() }))
      .filter((l: any) => l.label && /^(https:\/\/|tel:|mailto:|geo:)/i.test(l.url))
      .slice(0, 4);
    if (ok.length) o.links = ok;
    else delete o.links;
  }
  if (a.leave_minutes != null) {
    const m = Math.round(+a.leave_minutes);
    if (m > 0 && m <= 24 * 60) o.lead = m;
    else delete o.lead;
  }
  return o;
}

/** colour / important / spare / event fields of `a` onto a note. */
function looks(o: Note, a: any) {
  if (a.color != null) {
    const c = String(a.color) as Color;
    if (!COLORS.includes(c)) throw new Error(`Unknown colour ${a.color}`);
    o.color = c === 'ink' ? undefined : c;
    o.important = c === 'red' || undefined;
  }
  if (a.important != null) {
    o.important = !!a.important || undefined;
    if (a.important) o.color = 'red';
    else if (o.color === 'red') delete o.color;
  }
  if (!o.color) delete o.color;
  if (!o.important) delete o.important;
  if (a.spare != null) o.spare = !!a.spare || undefined;
  if (!o.spare) delete o.spare;
  if (a.event != null) {
    if (!a.event) delete o.event;
    else {
      const m = /^(.*?)\|(.*)\|(\d+)$/.exec(String(a.event));
      if (!m) throw new Error('event must be the event: key from the calendar list');
      o.event = { src: m[1], uid: m[2], start: +m[3], title: String(a.event_title ?? o.title ?? '') };
    }
  }
}

function patchItem(it: Item, a: any): Item {
  const o = { ...it };
  if (a.text != null) o.text = String(a.text);
  if (a.done != null) o.done = !!a.done;
  else if (a.due) o.done = false; // scheduling an item reopens it
  if (!o.done) delete o.done;
  return needs(timing(o, a), a);
}

function applyItems(items: Item[], patches: any[]): Item[] {
  const out = [...items];
  for (const p of patches ?? []) {
    if (!p.id) {
      out.push(patchItem({ id: uid(), text: '' }, p));
      continue;
    }
    const i = out.findIndex((x) => x.id === p.id);
    if (i < 0) throw new Error(`No item with id ${p.id} in this note`);
    if (p.remove) out.splice(i, 1);
    else out[i] = patchItem(out[i], p);
  }
  return out;
}

const live = (id: unknown) => {
  const n = get(String(id));
  if (!n || n.deleted) throw new Error(`No note with id ${id}`);
  return n;
};
const name = (n: Note) => `“${n.title || 'Untitled'}”`;

/**
 * Run one AI tool call. Records undo state and a human summary into `done`.
 * Returns the response sent back to the model.
 */
export function run(tool: string, a: any, undo: Undo, done: string[]): object {
  try {
    const keep = (id: string) => id in undo || (undo[id] = get(id) ? structuredClone(get(id)!) : null);
    let n: Note;
    if (tool === 'create_note') {
      const type: ListType = TYPES.includes(a.type) ? a.type : a.items?.length ? 'check' : 'note';
      const now = Date.now();
      const draft: Note = { id: uid(), title: String(a.title ?? ''), type, body: '', items: [], created: now, updated: now };
      if (a.pinned) draft.pinned = true;
      looks(draft, a);
      timing(draft, a);
      needs(draft, a);
      if (type === 'note') draft.body = String(a.body ?? (a.items ?? []).map((i: any) => i.text).join('\n'));
      else {
        draft.items = applyItems([], a.items);
        if (a.body) draft.items.unshift(...String(a.body).split('\n').filter((t) => t.trim()).map((text) => ({ id: uid(), text })));
        if (!draft.items.length) draft.items = [{ id: uid(), text: '' }];
      }
      keep(draft.id);
      n = put(draft);
      done.push(`Created ${name(n)}`);
    } else if (tool === 'update_note') {
      const old = live(a.id);
      let next: Note = structuredClone(old);
      if (a.type && TYPES.includes(a.type)) next = { ...next, ...convertType(next, a.type) };
      if (a.title != null) next.title = String(a.title);
      if (a.body != null) next.body = String(a.body);
      if (a.pinned != null) next.pinned = !!a.pinned || undefined;
      looks(next, a);
      timing(next, a);
      needs(next, a);
      if (a.items?.length) {
        if (next.type === 'note') throw new Error('This is a text note: edit its body, or also pass type to make it a list');
        // drop the blank placeholder item a conversion may have left
        next.items = applyItems(next.items, a.items).filter((i, _, all) => i.text.trim() || all.length === 1);
      }
      keep(old.id);
      n = put(next);
      const only = (k: string[]) => Object.keys(a).every((x) => x === 'id' || k.includes(x));
      const resched = only(['due', 'repeat']) || (only(['items']) && a.items.every((p: any) => Object.keys(p).every((x) => ['id', 'due', 'repeat'].includes(x))));
      done.push(`${resched ? 'Rescheduled' : 'Edited'} ${name(n)}`);
    } else if (tool === 'delete_note') {
      const old = live(a.id);
      keep(old.id);
      remove(old.id);
      done.push(`Deleted ${name(old)}`);
      return { ok: true };
    } else if (tool === 'remember' || tool === 'forget') {
      const now = Date.now();
      const cur = get(ABOUT_ID);
      const base: Note = cur && !cur.deleted ? structuredClone(cur) : { id: ABOUT_ID, title: 'About me', type: 'bullet', body: '', items: [], created: now, updated: now };
      if (base.type === 'note') Object.assign(base, convertType(base, 'bullet'));
      keep(ABOUT_ID);
      if (tool === 'remember') {
        const fact = String(a.fact ?? '').trim();
        if (!fact) throw new Error('Empty fact');
        if (!base.items.some((i) => i.text.trim().toLowerCase() === fact.toLowerCase())) base.items = [...base.items.filter((i) => i.text.trim()), { id: uid(), text: fact }];
        put({ ...base, deleted: undefined });
        done.push(`Remembered: ${fact}`);
      } else {
        const q = String(a.text ?? '').trim().toLowerCase();
        const gone = base.items.filter((i) => q && i.text.toLowerCase().includes(q));
        if (!gone.length) return { error: 'Nothing in About me matches that' };
        base.items = base.items.filter((i) => !gone.includes(i));
        put(base);
        done.push(`Forgot: ${gone.map((i) => i.text).join('; ')}`);
      }
      return { ok: true };
    } else throw new Error(`Unknown tool ${tool}`);
    return { ok: true, note: notesToText([n]) };
  } catch (e: any) {
    return { error: e.message || String(e) };
  }
}

/** Put every touched note back the way it was. */
export function revert(undo: Undo) {
  for (const [id, prev] of Object.entries(undo)) prev ? put({ ...prev }) : remove(id);
}
