import { useRef, useState } from 'preact/hooks';
import { atSlot, colorOf, create, get, put, toggleItem, useNotes, type Color, type Slot } from '../store';
import { ago, fmtDue, nextAfter } from '../time';
import { useSettings } from '../settings';
import { syncOn } from '../sync';
import { go } from '../router';
import { NoteRow } from './NoteRow';
import { Icon } from '../icons';

interface Timed {
  color: Color;
  slot?: Slot;
  key: string;
  text: string;
  sub: string;
  at: number;
  late: boolean;
  noteId: string;
  itemId?: string;
  check: boolean;
  repeating: boolean;
}

const DAY = 864e5;
const TODAY_MAX = 3; // the day's page shows three things; the rest wait behind "more"

/* Pencil suggestions: quiet, written in pencil under a row, kept or rubbed out with one tap. */
const RUBBED = 'memory.rubbed';
const rubbed = (): string[] => {
  try {
    return JSON.parse(localStorage.getItem(RUBBED) || '[]');
  } catch {
    return [];
  }
};
const rubOut = (k: string) => localStorage.setItem(RUBBED, JSON.stringify([...rubbed(), k].slice(-200)));

/** Moves a note or item to tomorrow morning. */
function toTomorrow(t: Timed) {
  const n = get(t.noteId);
  if (!n) return;
  const when = atSlot(Date.now() + DAY, 'morning');
  if (t.itemId) put({ ...n, items: n.items.map((i) => (i.id === t.itemId ? { ...i, due: when, slot: 'morning' as Slot } : i)) });
  else put({ ...n, due: when, slot: 'morning' });
}

export function Home() {
  const notes = useNotes();
  const [text, setText] = useState('');
  const now = Date.now();
  const horizon = now + 14 * 864e5;

  const timed: Timed[] = [];
  for (const n of notes) {
    if (n.due) {
      const at = n.repeat && n.due < now ? nextAfter(n.due, n.repeat, now) : n.due;
      timed.push({
        color: colorOf(n),
        slot: n.slot,
        key: n.id,
        text: n.title || 'Untitled',
        sub: '',
        at,
        late: at < now,
        noteId: n.id,
        check: false,
        repeating: !!n.repeat,
      });
    }
    for (const it of n.items)
      if (it.due && !it.done)
        timed.push({
          color: colorOf(n),
          slot: it.slot,
          key: it.id,
          text: it.text || '…',
          sub: n.title,
          at: it.due,
          late: it.due < now,
          noteId: n.id,
          itemId: it.id,
          check: n.type === 'check',
          repeating: !!it.repeat,
        });
  }
  const upcoming = timed
    .filter((t) => t.at < horizon)
    .sort((a, b) => a.at - b.at)
    .slice(0, 30);
  const endOfDay = new Date().setHours(23, 59, 59, 999);
  const today = upcoming.filter((t) => t.at <= endOfDay);
  const later = upcoming.filter((t) => t.at > endOfDay);
  const [more, setMore] = useState(false);
  const [, redraw] = useState(0);
  const gone = rubbed();
  const s = useSettings();

  // hold + to talk (Ramble); tap + to add
  const hold = useRef<ReturnType<typeof setTimeout> | null>(null);
  const held = useRef(false);
  const press = () => {
    held.current = false;
    hold.current = setTimeout(() => ((held.current = true), navigator.vibrate?.(12), go('ramble')), 480);
  };
  const release = () => hold.current && clearTimeout(hold.current);

  const row = (t: Timed) => {
    const hint = t.late && now - t.at > 36e5 && !t.repeating && !gone.includes(t.key + ':' + t.at); // over an hour late
    return (
      <div key={t.key + t.at}>
        <div class="trow">
          {t.check ? <input type="checkbox" onChange={() => toggleItem(t.noteId, t.itemId!)} /> : <span class={'dot note c-' + t.color} />}
          <a href={`#/note/${t.noteId}`} class="trow-main">
            <span>{t.text}</span>
            {t.sub && <span class="faint"> · {t.sub}</span>}
          </a>
          <span class={'due' + (t.late ? ' late' : '')}>{fmtDue(t.at, t.slot)}</span>
        </div>
        {hint && (
          <div class="pencil">
            <span>move to tomorrow morning?</span>
            <button onClick={() => toTomorrow(t)}>keep</button>
            <button onClick={() => (rubOut(t.key + ':' + t.at), redraw((x) => x + 1))}>rub out</button>
          </div>
        )}
      </div>
    );
  };
  const pinned = notes.filter((n) => n.pinned);
  const spare = notes.filter((n) => n.spare);
  const recent = notes.filter((n) => !n.pinned).slice(0, 5);

  return (
    <div class="page">
      <h1 class="date">{new Date().toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric' })}</h1>
      {syncOn() && (
        <p class={'synced' + (s.syncError ? ' off' : '')} title={s.syncError || undefined}>
          <span />
          {s.syncError ? 'not synced' : s.lastSync ? `synced ${ago(s.lastSync)}` : 'syncing…'}
        </p>
      )}

      <form
        class="capture with-mic"
        onSubmit={(e) => {
          e.preventDefault();
          if (!text.trim()) return;
          create('note', text.trim());
          setText('');
        }}
      >
        <input placeholder="Capture a thought · hold + to talk" value={text} onInput={(e) => setText((e.target as HTMLInputElement).value)} />
        <button
          type="submit"
          class="icon mic-btn"
          aria-label="Add. Hold to talk instead (Ramble)."
          title="Add · hold to talk"
          onPointerDown={press}
          onPointerUp={release}
          onPointerLeave={release}
          onPointerCancel={release}
          onContextMenu={(e) => e.preventDefault()}
          onClick={(e) => held.current && e.preventDefault()}
        >
          <Icon n="plus" />
        </button>
      </form>

      <section>
        <h2>Today</h2>
        {today.length === 0 && <p class="faint calm">Nothing due today.</p>}
        {(more ? today : today.slice(0, TODAY_MAX)).map(row)}
        {more && later.length > 0 && <h2 class="sub-h">Next two weeks</h2>}
        {more && later.map(row)}
        {!more && today.length + later.length > Math.min(today.length, TODAY_MAX) && (
          <button class="more-link" onClick={() => setMore(true)}>
            {[today.length > TODAY_MAX && `${today.length - TODAY_MAX} more today`, later.length > 0 && `${later.length} later`].filter(Boolean).join(' · ')}
          </button>
        )}
      </section>

      {spare.length > 0 && (
        <section>
          <h2>Spare</h2>
          {spare.map((n) => (
            <NoteRow key={n.id} n={n} />
          ))}
        </section>
      )}

      {pinned.length > 0 && (
        <section>
          <h2>Pinned</h2>
          {pinned.map((n) => (
            <NoteRow key={n.id} n={n} />
          ))}
        </section>
      )}

      {recent.length > 0 && (
        <section>
          <h2>Recent</h2>
          {recent.map((n) => (
            <NoteRow key={n.id} n={n} />
          ))}
        </section>
      )}

      {!notes.length && (
        <p class="empty">
          Nothing yet. Capture a thought above, or{' '}
          <a href="#/notes" onClick={(e) => (e.preventDefault(), go('note/' + create('check').id))}>
            start a list
          </a>
          .
        </p>
      )}
    </div>
  );
}
