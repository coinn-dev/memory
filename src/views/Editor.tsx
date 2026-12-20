import { Links } from './Links';
import { vaultUnlocked } from '../vault';
import { toast, withUndo } from '../toast';
import { parseWhen } from '../when';
import { Sheet } from './Sheet';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import {
  colorOf,
  COLOR_NAME,
  COLORS,
  convertType,
  get,
  isEmpty,
  put,
  remove,
  rollRepeat,
  subscribe,
  uid,
  type Color,
  type Item,
  type ListType,
  type Note,
  type Repeat,
  type Slot,
} from '../store';
import { fmtDue } from '../time';
import { go } from '../router';
import { Icon } from '../icons';
import { DuePicker } from './DuePicker';
import { hlOf } from '../cal';

/** Opens Google Calendar with this note filled in as an event (one hour, or the slot's two). */
function gcalLink(n: Note): string {
  const f = (t: number) => new Date(t).toISOString().replace(/[-:]/g, '').replace(/\.\d{3}/, '');
  const end = n.due! + (n.slot ? 2 : 1) * 36e5;
  const text = n.type === 'note' ? n.body : n.items.map((i) => (n.type === 'check' ? (i.done ? '☑ ' : '☐ ') : '• ') + i.text).join('\n');
  const q = new URLSearchParams({ action: 'TEMPLATE', text: n.title || 'Memory', dates: `${f(n.due!)}/${f(end)}`, details: text.slice(0, 1500) });
  if (n.repeat) q.set('recur', 'RRULE:FREQ=' + { day: 'DAILY', week: 'WEEKLY', month: 'MONTHLY' }[n.repeat as 'day' | 'week' | 'month']);
  return 'https://calendar.google.com/calendar/render?' + q;
}

export const TYPES: [ListType, string][] = [
  ['note', 'Text'],
  ['check', 'Checklist'],
  ['bullet', 'Bullets'],
  ['number', 'Numbered'],
];

const newItem = (): Item => ({ id: uid(), text: '' });
const back = () => (history.length > 1 ? history.back() : go('notes'));
const grow = (el: HTMLTextAreaElement | null) => {
  if (el) ((el.style.height = 'auto'), (el.style.height = el.scrollHeight + 'px'));
};

/** Three inks to start with; the rest are one tap away. */
const BASIC: Color[] = ['ink', 'red', 'indigo'];

export function Editor({ id }: { id: string }) {
  const [n, setN] = useState(() => get(id));
  const [allInks, setAllInks] = useState(false);
  const latest = useRef(n);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const [picker, setPicker] = useState<string | null>(null); // 'note' or an item id
  const [palette, setPalette] = useState(false);
  const [focus, setFocus] = useState<number | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLTextAreaElement>(null);
  const title = useRef<HTMLInputElement>(null);

  const flush = () => {
    if (!timer.current || !latest.current) return;
    clearTimeout(timer.current);
    timer.current = undefined;
    latest.current = put(latest.current);
  };

  const update = (patch: Partial<Note>) => {
    const next = { ...latest.current!, ...patch };
    latest.current = next;
    setN(next);
    clearTimeout(timer.current);
    timer.current = setTimeout(flush, 400);
  };

  useEffect(() => {
    if (latest.current && isEmpty(latest.current)) title.current?.focus();
    const hide = () => document.visibilityState === 'hidden' && flush();
    document.addEventListener('visibilitychange', hide);
    addEventListener('pagehide', flush);
    // Accept newer versions arriving from sync while the note is open (if not mid-edit).
    const unsub = subscribe((fromSync) => {
      const g = get(id);
      if (fromSync && !timer.current && g && g.updated > (latest.current?.updated ?? 0)) {
        latest.current = g;
        setN(g);
      }
    });
    return () => {
      document.removeEventListener('visibilitychange', hide);
      removeEventListener('pagehide', flush);
      unsub();
      flush();
      const cur = get(id);
      if (cur && !cur.deleted && isEmpty(cur)) remove(id);
    };
  }, [id]);

  useEffect(() => grow(body.current));
  // Layout effect: move focus in the same commit so fast typing never lands in the old field.
  useLayoutEffect(() => {
    if (focus === null) return;
    const el = list.current?.querySelectorAll<HTMLInputElement>('input.it')[focus];
    el?.focus();
    el?.setSelectionRange(el.value.length, el.value.length);
    setFocus(null);
  }, [focus]);

  if (!n || n.deleted)
    return (
      <div class="empty">
        Note not found. <a href="#/notes">Back</a>
      </div>
    );
  if (n.vault && !vaultUnlocked())
    return (
      <div class="empty">
        This is a private note. <a href="#/private">Unlock private notes</a> to open it.
      </div>
    );

  const items = n.items;
  const cur = () => latest.current!.items;
  const setItem = (i: number, patch: Partial<Item>) =>
    update({
      items: cur().map((it, k) => (k === i ? { ...it, ...patch } : it)),
    });
  const insert = (i: number) => {
    const c = cur();
    update({ items: [...c.slice(0, i), newItem(), ...c.slice(i)] });
    setFocus(i);
  };
  const toggle = (i: number) => {
    const it = items[i];
    setItem(i, it.repeat && it.due && !it.done ? rollRepeat(it) : { done: !it.done });
  };

  const switchType = (t: ListType) => t !== n.type && update(convertType({ ...n, items }, t));

  const onKey = (e: KeyboardEvent, i: number) => {
    const el = e.target as HTMLInputElement;
    if (e.key === 'Enter' && !e.isComposing) {
      e.preventDefault();
      // "dentist tue 3pm" → "dentist", due Tue 15:00
      const it = cur()[i];
      const w = it && !it.due ? parseWhen(it.text) : null;
      if (w) {
        setItem(i, { text: w.text, due: w.due, slot: w.slot, repeat: w.repeat ?? '' });
        toast(`Set for ${fmtDue(w.due, w.slot)}`, () => setItem(i, { text: it.text, due: undefined, slot: undefined, repeat: '' }));
      }
      insert(i + 1);
    } else if (e.key === 'Backspace' && !el.value) {
      e.preventDefault();
      update({ items: cur().filter((_, k) => k !== i) });
      setFocus(Math.max(0, i - 1));
    } else if (e.key === 'ArrowUp' && i > 0) setFocus(i - 1);
    else if (e.key === 'ArrowDown' && i < items.length - 1) setFocus(i + 1);
  };

  const pickerTarget = picker === 'note' ? n : items.find((i) => i.id === picker);
  const setDue = (due: number | undefined, repeat: Repeat, slot?: Slot) =>
    picker === 'note'
      ? update({ due, repeat, slot })
      : setItem(
          items.findIndex((i) => i.id === picker),
          { due, repeat, slot, done: false },
        );
  const color = colorOf(n);

  const late = (t?: number, r?: Repeat) => !!t && !r && t < Date.now();
  const doneCount = items.filter((i) => i.done).length;
  const isList = n.type !== 'note';

  return (
    <div class="editor">
      <header class="bar">
        <button class="icon" onClick={back} aria-label="Back">
          <Icon n="back" />
        </button>
        <div class="grow" />
        {n.due && (
          <button class={'due' + (late(n.due, n.repeat) ? ' late' : '')} onClick={() => setPicker('note')}>
            {fmtDue(n.due, n.slot)}
            {n.repeat && ' ↻'}
          </button>
        )}
        <button class="icon" onClick={() => setPicker('note')} aria-label="Remind">
          <Icon n="clock" />
        </button>
        <button
          class={'icon' + (n.vault ? ' on' : '')}
          aria-label={n.vault ? 'Private: make it a normal note' : 'Make private'}
          title={n.vault ? 'Private note · tap to make it a normal note' : 'Make private'}
          onClick={() => {
            if (!vaultUnlocked()) return go('private'); // set up or unlock private notes first
            flush();
            const cur = get(id)!;
            put({ ...cur, vault: !cur.vault || undefined });
            toast(cur.vault ? 'Now a normal note' : 'Private: hidden and encrypted. Find it under Private notes');
          }}
        >
          <Icon n={n.vault ? 'lock' : 'unlock'} />
        </button>
        <button class={'icon' + (n.pinned ? ' on' : '')} onClick={() => update({ pinned: !n.pinned })} aria-label="Pin">
          <Icon n="pin" />
        </button>
        <button class={'icon color-btn c-' + color} onClick={() => setPalette(true)} aria-label={`Dot colour: ${COLOR_NAME[color]}`} title="Dot colour">
          <span />
        </button>
        <button
          class="icon"
          aria-label="Delete"
          onClick={() => {
            clearTimeout(timer.current);
            timer.current = undefined;
            withUndo(id, `Deleted ${n.title || 'note'}`, () => remove(id));
            back();
          }}
        >
          <Icon n="trash" />
        </button>
      </header>
      {(n.links?.length || n.lead) && (
        <div class="note-links">
          <Links links={n.links} lead={n.lead} due={n.due} />
        </div>
      )}
      {n.due && (
        <a class="gcal" href={gcalLink(n)} target="_blank" rel="noopener">
          Add to Google Calendar
        </a>
      )}

      <input
        ref={title}
        class="title"
        placeholder="Title"
        value={n.title}
        onInput={(e) => update({ title: (e.target as HTMLInputElement).value })}
        onKeyDown={(e) => {
          if (e.key !== 'Enter') return;
          e.preventDefault();
          const w = !n.due ? parseWhen(n.title) : null;
          if (w) {
            const was = n.title;
            update({ title: w.text, due: w.due, slot: w.slot, repeat: w.repeat ?? '' });
            toast(`Set for ${fmtDue(w.due, w.slot)}`, () => update({ title: was, due: undefined, slot: undefined, repeat: '' }));
          }
          isList ? (items.length ? setFocus(0) : insert(0)) : body.current?.focus();
        }}
      />

      <div class="seg small">
        {TYPES.map(([t, label]) => (
          <button key={t} class={n.type === t ? 'on' : ''} onClick={() => switchType(t)}>
            {label}
          </button>
        ))}
      </div>

      <div class="meta-row">
        <button
          class={'chip' + (n.spare ? ' on' : '')}
          onClick={() => update({ spare: !n.spare || undefined })}
          title="Someday: on the Spare list, no date needed"
        >
          {n.spare ? '✓ Spare' : '+ Spare'}
        </button>
        {n.event && (
          <span class={'evlink hl-' + hlOf(n.event.src)}>
            ✎ {n.event.title} ·{' '}
            {new Date(n.event.start).toLocaleDateString([], {
              weekday: 'short',
              day: 'numeric',
              month: 'short',
            })}
          </span>
        )}
      </div>

      {(!isList || n.body) && (
        <textarea
          ref={body}
          class="body"
          placeholder="Write…"
          value={n.body}
          onInput={(e) => (update({ body: (e.target as HTMLTextAreaElement).value }), grow(e.target as HTMLTextAreaElement))}
        />
      )}

      {isList && (
        <div class="items" ref={list}>
          {items.map((it, i) => (
            <div key={it.id} class={'item' + (it.done ? ' done' : '')}>
              <span class="mark">
                {n.type === 'check' ? <input type="checkbox" checked={!!it.done} onChange={() => toggle(i)} /> : n.type === 'number' ? `${i + 1}.` : '•'}
              </span>
              <input
                class="it"
                value={it.text}
                placeholder="List item"
                onInput={(e) => setItem(i, { text: (e.target as HTMLInputElement).value })}
                onKeyDown={(e) => onKey(e, i)}
              />
              {it.due ? (
                <button class={'due' + (!it.done && it.due < Date.now() ? ' late' : '')} onClick={() => setPicker(it.id)}>
                  {fmtDue(it.due, it.slot)}
                  {it.repeat && ' ↻'}
                </button>
              ) : (
                <button class="icon faint" onClick={() => setPicker(it.id)} aria-label="Remind">
                  <Icon n="clock" s={16} />
                </button>
              )}
              {(it.links?.length || it.lead) && (
                <div class="item-links">
                  <Links links={it.links} lead={it.lead} due={it.due} />
                </div>
              )}
            </div>
          ))}
          <div class="row">
            <button class="ghost" onClick={() => insert(items.length)}>
              + Add item
            </button>
            {doneCount > 0 && (
              <button class="ghost faint" onClick={() => update({ items: items.filter((i) => !i.done) })}>
                Clear {doneCount} done
              </button>
            )}
          </div>
        </div>
      )}

      {picker && pickerTarget && (
        <DuePicker due={pickerTarget.due} repeat={pickerTarget.repeat} slot={pickerTarget.slot} onChange={setDue} onClose={() => setPicker(null)} />
      )}

      {palette && (
        <Sheet onClose={() => setPalette(false)}>
          {(close) => (
            <>
              <h3>Dot colour</h3>
              <p class="sub">Shown on the calendar, wallpaper and widget. Red means important.</p>
              <div class="swatches">
                {(allInks || !BASIC.includes(color) ? COLORS : BASIC).map((c) => (
                  <button
                    key={c}
                    class={'swatch c-' + c + (color === c ? ' on' : '')}
                    aria-label={COLOR_NAME[c]}
                    title={COLOR_NAME[c]}
                    onClick={() => (
                      update({
                        color: c === 'ink' ? undefined : c,
                        important: c === 'red' || undefined,
                      }),
                      close()
                    )}
                  >
                    <span />
                  </button>
                ))}
                {!allInks && BASIC.includes(color) && (
                  <button class="swatch more-inks" aria-label="More colours" title="More colours" onClick={() => setAllInks(true)}>
                    +
                  </button>
                )}
              </div>
            </>
          )}
        </Sheet>
      )}
    </div>
  );
}
