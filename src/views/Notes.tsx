import { useState } from 'preact/hooks';
import { create, privateCount, useNotes, type ListType } from '../store';
import { useSettings } from '../settings';
import { vaultSetUp } from '../vault';
import { go } from '../router';
import { Icon } from '../icons';
import { TYPES } from './Editor';
import { NoteRow, preview } from './NoteRow';
import { entries, sourceName, useCalendar } from '../cal';
import { fmtDue } from '../time';

export function Notes() {
  const notes = useNotes();
  useCalendar();
  const [q, setQ] = useState('');
  const [type, setType] = useState<ListType | ''>('');
  const [adding, setAdding] = useState(false);

  const needle = q.trim().toLowerCase();
  const shown = notes.filter(
    (n) =>
      (!type || n.type === type) &&
      (!needle || (n.title + '\n' + n.body + '\n' + n.items.map((i) => i.text).join('\n') + preview(n)).toLowerCase().includes(needle)),
  );

  // Calendar events match too: a year back and a year ahead (not your own notes, they're above already).
  const DAY = 864e5;
  const events = needle.length > 1 ? entries(Date.now() - 365 * DAY, Date.now() + 365 * DAY).filter((e) => e.src !== 'memory' && (e.title + ' ' + (e.where ?? '')).toLowerCase().includes(needle)).slice(0, 30) : [];

  const add = (t: ListType) => go('note/' + create(t).id);

  return (
    <div class="page">
      <div class="search">
        <Icon n="search" s={18} />
        <input placeholder="Search notes and calendar" aria-label="Search notes and calendar" value={q} onInput={(e) => setQ((e.target as HTMLInputElement).value)} />
        <button class="icon" onClick={() => setAdding(!adding)} aria-label="New">
          <Icon n={adding ? 'x' : 'plus'} />
        </button>
      </div>

      {adding ? (
        <div class="chips">
          {TYPES.map(([t, label]) => (
            <button key={t} class="chip" onClick={() => add(t)}>
              {label}
            </button>
          ))}
        </div>
      ) : (
        <div class="chips">
          {[['', 'All'] as [ListType | '', string], ...TYPES].map(([t, label]) => (
            <button key={t} class={'chip' + (type === t ? ' on' : '')} onClick={() => setType(t)}>
              {label}
            </button>
          ))}
        </div>
      )}

      {!useSettings().privateHidden && vaultSetUp() && !q && (
        <a class="nrow private-row" href="#/private">
          <Icon n="lock" s={16} />
          <div class="nrow-main">
            <div class="t">Private notes</div>
            <div class="p">{privateCount() ? `${privateCount()} · locked and encrypted` : 'Locked and encrypted'}</div>
          </div>
        </a>
      )}
      {shown.map((n) => <NoteRow key={n.id} n={n} />)}
      {events.length > 0 && (
        <>
          <h2 class="sec">Calendar</h2>
          {events.map((e) => (
            <a key={e.key} class="nrow" href={`#/calendar/${new Date(e.start).toLocaleDateString('en-CA')}`}>
              <div class="nrow-main">
                <div class="t">{e.title}</div>
                <div class="p">{sourceName(e.src)}{e.where ? ' · ' + e.where : ''}</div>
              </div>
              <span class="due">{e.allDay ? new Date(e.start).toLocaleDateString([], { day: 'numeric', month: 'short' }) : fmtDue(e.start)}</span>
            </a>
          ))}
        </>
      )}
      {!shown.length && !events.length && <p class="empty">{notes.length ? 'No matches.' : 'No notes yet. Tap + to create one.'}</p>}
    </div>
  );
}
