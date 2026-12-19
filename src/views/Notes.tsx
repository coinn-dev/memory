import { useState } from 'preact/hooks';
import { create, useNotes, type ListType } from '../store';
import { go } from '../router';
import { Icon } from '../icons';
import { TYPES } from './Editor';
import { NoteRow, preview } from './NoteRow';

export function Notes() {
  const notes = useNotes();
  const [q, setQ] = useState('');
  const [type, setType] = useState<ListType | ''>('');
  const [adding, setAdding] = useState(false);

  const needle = q.trim().toLowerCase();
  const shown = notes.filter(
    (n) =>
      (!type || n.type === type) &&
      (!needle || (n.title + '\n' + n.body + '\n' + n.items.map((i) => i.text).join('\n') + preview(n)).toLowerCase().includes(needle)),
  );

  const add = (t: ListType) => go('note/' + create(t).id);

  return (
    <div class="page">
      <div class="search">
        <Icon n="search" s={18} />
        <input placeholder="Search" value={q} onInput={(e) => setQ((e.target as HTMLInputElement).value)} />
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

      {shown.map((n) => <NoteRow key={n.id} n={n} />)}
      {!shown.length && <p class="empty">{notes.length ? 'No matches.' : 'No notes yet. Tap + to create one.'}</p>}
    </div>
  );
}
