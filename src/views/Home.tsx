import { Links } from './Links';
import { parseWhen } from '../when';
import { toast } from '../toast';
import { Sheet } from './Sheet';
import { syncNow } from '../sync';

/** Sync errors in plain words. */
function explainSync(e: string): string {
  if (/offline|network|failed to fetch|connection/i.test(e)) return "No internet right now. Your notes are safe on this device and will sync when you're back online.";
  if (/sign in|401|403|consent/i.test(e)) return 'Google needs you to sign in again: Settings → Sync → Sign in with Google.';
  if (/404/.test(e)) return "The sync file wasn't found. Tap Sync now to make a fresh one.";
  if (/quota|429|rate/i.test(e)) return 'Google is busy right now. Memory will try again in a couple of minutes.';
  return e;
}
import { withUndo } from '../toast';
import { useState } from 'preact/hooks';
import { atSlot, colorOf, create, get, put, remove, toggleItem, useNotes, type Color, type Slot } from '../store';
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
const LEFT_MAX = 3;
const TODAY_MAX = 3; // the day's page shows three things; the rest wait behind "more"

const cap = (x: string) => x[0].toUpperCase() + x.slice(1);
const midnight = (t: number) => new Date(t).setHours(0, 0, 0, 0);
/** Under "Today" the day is already said: only the time of day. */
const timeOnly = (t: Timed) => (t.slot ? cap(t.slot) : new Date(t.at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }));
/** Under "Left over" only the day matters. */
function dayOnly(t: Timed) {
  const days = Math.round((midnight(Date.now()) - midnight(t.at)) / DAY);
  if (days === 1) return 'Yesterday';
  return new Date(t.at).toLocaleDateString([], days < 7 ? { weekday: 'long' } : { month: 'short', day: 'numeric' });
}
/** A list whose own to-dos are showing doesn't need a row of its own as well. */
const noDoubles = (l: Timed[]) => l.filter((t) => t.itemId || !l.some((x) => x.itemId && x.noteId === t.noteId));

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
    .sort((a, b) => a.at - b.at);
  const endOfDay = new Date().setHours(23, 59, 59, 999);
  const startOfDay = midnight(now);
  const old = upcoming.filter((t) => t.at < startOfDay);
  const left = noDoubles(old);
  const today = noDoubles(upcoming.filter((t) => t.at >= startOfDay && t.at <= endOfDay));
  const later = noDoubles(upcoming.filter((t) => t.at > endOfDay)).slice(0, 30);
  const [more, setMore] = useState(false);
  const [allLeft, setAllLeft] = useState(false);
  const s = useSettings();
  const [syncInfo, setSyncInfo] = useState(false);

  const row = (t: Timed, when: string, late = false) => {
    return (
      <div key={t.key + t.at}>
        <div class={'trow note c-' + t.color}>
          {t.check ? <input type="checkbox" aria-label={`Done: ${t.text}`} onChange={() => withUndo(t.noteId, `Ticked off ${t.text}`, () => toggleItem(t.noteId, t.itemId!))} /> : <span class={'dot note c-' + t.color} />}
          <a href={`#/note/${t.noteId}`} class="trow-main">
            <span>{t.text}</span>
            {t.sub && <span class="faint"> · {t.sub}</span>}
            {(() => {
              const k = t.itemId ? get(t.noteId)?.items.find((i) => i.id === t.itemId)?.streak : undefined;
              return k && k > 1 ? <span class="streak"> · {k} in a row</span> : null;
            })()}
          </a>
          {(() => {
            const n = get(t.noteId), it = t.itemId ? n?.items.find((i) => i.id === t.itemId) : undefined;
            const src = it ?? n;
            return src && <Links links={src.links} lead={src.lead} due={t.at} compact />;
          })()}
          <span class={'due' + (late ? ' late' : '')}>{when}</span>
        </div>
      </div>
    );
  };
  const pinned = notes.filter((n) => n.pinned);
  const spare = notes.filter((n) => n.spare);
  const leftShown = allLeft ? left : left.slice(0, LEFT_MAX);
  const todayShown = more ? today : today.slice(0, TODAY_MAX);
  // Recent is for what isn't already on this page
  const seen = new Set([...leftShown, ...todayShown].map((t) => t.noteId));
  const recent = notes.filter((n) => !n.pinned && !n.spare && !seen.has(n.id)).slice(0, 5);
  const movable = old.filter((t) => !t.repeating);
  const moveAll = () => {
    const before = [...new Set(movable.map((t) => t.noteId))].map((id) => structuredClone(get(id)!));
    movable.forEach(toTomorrow);
    toast('Moved to tomorrow morning', () => before.forEach((n) => put({ ...n })));
  };

  return (
    <div class="page home">
      <header class="home-head">
      <h1 class="date">{new Date().toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric' })}</h1>
      {syncOn() && (
        <button class={'synced' + (s.syncError ? ' off' : '')} onClick={() => setSyncInfo(true)} aria-label={s.syncError ? 'Not synced. Tap for why' : s.lastSync ? `Synced ${ago(s.lastSync)}` : 'Syncing'}>
          <span />
          {s.syncError ? 'Not synced' : s.lastSync ? '' : 'Syncing…'}
        </button>
      )}
      </header>
      {syncInfo && (
        <Sheet onClose={() => setSyncInfo(false)}>
          {(close) => (
            <div class="sync-info">
              <h2>Sync</h2>
              <p>
                {s.google ? `Google Drive${s.googleEmail ? ' · ' + s.googleEmail : ''}` : 'GitHub Gist'}
                <br />
                <span class="faint">{s.lastSync ? `Last synced ${ago(s.lastSync)} (${new Date(s.lastSync).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })})` : 'Not synced yet'}</span>
              </p>
              {s.syncError && <p class="late">{explainSync(s.syncError)}</p>}
              <p class="faint">Syncs by itself when you change something, when you open Memory, and every 2 minutes.</p>
              <div class="row">
                <button class="ghost" onClick={() => syncNow()}>
                  Sync now
                </button>
                <button class="ghost faint" onClick={() => (close(), go('settings'))}>
                  Settings
                </button>
              </div>
            </div>
          )}
        </Sheet>
      )}

      <form
        class="capture with-mic"
        onSubmit={(e) => {
          e.preventDefault();
          if (!text.trim()) return;
          // "dentist tue 3pm" → a note "dentist" due Tuesday 15:00
          const w = parseWhen(text.trim());
          const n = create('note', w ? w.text : text.trim());
          if (w) {
            put({ ...n, due: w.due, slot: w.slot, repeat: w.repeat ?? '' });
            toast(`${w.text} · ${fmtDue(w.due, w.slot)}`, () => remove(n.id));
          } else toast(`Saved ${text.trim().slice(0, 40)}`, () => remove(n.id));
          setText('');
        }}
      >
        <input placeholder="Capture a thought" value={text} onInput={(e) => setText((e.target as HTMLInputElement).value)} />
        <button type="submit" class="icon mic-btn" aria-label="Add" title="Add">
          <Icon n="plus" />
        </button>
      </form>

      {left.length > 0 && (
        <section>
          <div class="sec-head">
            <h2>Left over</h2>
            {movable.length > 0 && <button onClick={moveAll}>{left.length > 1 ? 'Move all to tomorrow' : 'Move to tomorrow'}</button>}
          </div>
          {leftShown.map((t) => row(t, dayOnly(t)))}
          {left.length > leftShown.length && (
            <button class="more-link" onClick={() => setAllLeft(true)}>
              {left.length - leftShown.length} more
            </button>
          )}
        </section>
      )}

      <section>
        <h2>Today</h2>
        {today.length === 0 && <p class="faint calm">Nothing due today.</p>}
        {todayShown.map((t) => row(t, timeOnly(t), t.late))}
        {more && later.length > 0 && <h2 class="sub-h">Next two weeks</h2>}
        {more && later.map((t) => row(t, fmtDue(t.at, t.slot)))}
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
            <NoteRow key={n.id} n={n} bare />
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
