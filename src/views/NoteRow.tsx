import { colorOf, type Note } from '../store';
import { fmtDue } from '../time';

export function preview(n: Note): string {
  if (n.type === 'note') return n.body.trim().split('\n')[0] ?? '';
  const texts = n.items.map((i) => i.text).filter(Boolean);
  if (n.type === 'check') return [`${n.items.filter((i) => i.done).length}/${n.items.length}`, ...n.items.filter((i) => i.text && !i.done).map((i) => i.text)].join(' · ');
  return texts.join(' · ');
}

/** `bare` leaves the date off, for lists that are about the notes and not about when they're due. */
export function NoteRow({ n, bare }: { n: Note; bare?: boolean }) {
  return (
    <a class="nrow" href={`#/note/${n.id}`}>
      <div class="nrow-main">
        <div class="t">
          {colorOf(n) !== 'ink' && <span class={'cdot c-' + colorOf(n)} aria-hidden="true" />}
          {n.title || <span class="faint">Untitled</span>}
        </div>
        {preview(n) && <div class="p">{preview(n)}</div>}
      </div>
      {n.due && !bare && <span class={'due' + (!n.repeat && n.due < Date.now() ? ' late' : '')}>{fmtDue(n.due, n.slot)}</span>}
    </a>
  );
}
