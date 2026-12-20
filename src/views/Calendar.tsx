import { Links } from './Links';
import { withUndo } from '../toast';
import { Sheet } from './Sheet';
import { useEffect, useMemo, useRef, useState } from 'preact/hooks';
import { calPrefs, entries, hlOf, sourceName, useCalendar, type Entry } from '../cal';
import { create, get, put, slotLabel, toggleItem, useNotes } from '../store';
import { go } from '../router';
import { Icon } from '../icons';

const DAY = 864e5;
const EASE_MS = 460;

const startOfDay = (t: number) => new Date(t).setHours(0, 0, 0, 0);
const addDays = (t: number, n: number) => {
  const d = new Date(t);
  d.setDate(d.getDate() + n);
  return +d;
};
const monthKey = (y: number, m: number) => y * 12 + m;
const fromKey = (k: number) => [Math.floor(k / 12), k % 12] as const;

/** 42 day-starts covering the month, beginning on the preferred weekday. */
function gridDays(k: number, weekStart: number): number[] {
  const [y, m] = fromKey(k);
  const first = new Date(y, m, 1);
  const lead = (first.getDay() - weekStart + 7) % 7;
  return Array.from({ length: 42 }, (_, i) => +new Date(y, m, 1 - lead + i));
}

function bucket(list: Entry[], days: number[]): Map<number, Entry[]> {
  const map = new Map<number, Entry[]>(days.map((d) => [d, []]));
  const first = days[0];
  const last = days[days.length - 1];
  for (const e of list) {
    let d = Math.max(startOfDay(e.start), first);
    const stop = e.end > e.start ? e.end - 1 : e.start;
    for (let n = 0; d <= stop && d <= last && n < 42; n++, d = addDays(d, 1)) map.get(d)?.push(e);
  }
  return map;
}

const hm = (t: number) => new Date(t).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
/** Colour classes: a note's dot colour, or a calendar's soft highlight. */
const tone = (e: Entry) => (e.src === 'memory' ? 'note c-' + (e.color ?? 'ink') : 'ev hl-' + (e.hl ?? 'sky'));
const when = (e: Entry, day: number) => (e.allDay ? 'All day' : e.start < day ? '…' : e.slot ? slotLabel(e.slot) : hm(e.start));

function Grid({ k, sel, onPick, cls }: { k: number; sel: number; onPick?: (d: number) => void; cls: string }) {
  const { weekStart } = calPrefs();
  const days = gridDays(k, weekStart);
  const [, m] = fromKey(k);
  const map = bucket(entries(days[0], addDays(days[41], 1)), days);
  const today = startOfDay(Date.now());
  return (
    <div class={'cgrid ' + cls} aria-hidden={!onPick}>
      {days.map((d) => {
        const list = map.get(d)!;
        const dt = new Date(d);
        return (
          <button
            key={d}
            tabIndex={onPick ? 0 : -1}
            class={'cday' + (dt.getMonth() !== m ? ' out' : '') + (d === today ? ' today' : '') + (d === sel ? ' sel' : '')}
            onClick={() => onPick?.(d)}
            aria-label={
              dt.toLocaleDateString([], {
                weekday: 'long',
                month: 'long',
                day: 'numeric',
              }) + (list.length ? `, ${list.length} item${list.length > 1 ? 's' : ''}` : '')
            }
          >
            <span class="n">{dt.getDate()}</span>
            <span class="lines">
              {list.slice(0, 3).map((e) => (
                <i key={e.key} class={tone(e)}>
                  {e.title}
                </i>
              ))}
              {list.length > 3 && <i class="more">+{list.length - 3}</i>}
            </span>
            <span class="dots">
              {list.slice(0, 3).map((e) => (
                <i key={e.key} class={tone(e)} />
              ))}
            </span>
          </button>
        );
      })}
    </div>
  );
}

/** `day` (YYYY-MM-DD) opens on that day; `add` focuses the quick add. */
export function Calendar({ day, add: adding }: { day?: string; add?: boolean } = {}) {
  useNotes();
  useCalendar();
  const dm = day && /^(\d{4})-(\d\d)-(\d\d)$/.exec(day);
  const now = dm ? new Date(+dm[1], +dm[2] - 1, +dm[3]) : new Date();
  const [k, setK] = useState(monthKey(now.getFullYear(), now.getMonth()));
  const [sel, setSel] = useState(startOfDay(+now));
  const addInput = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (adding) setTimeout(() => addInput.current?.focus(), 350);
  }, []);
  const [leaving, setLeaving] = useState<{ k: number; dir: number } | null>(null);
  const [dir, setDir] = useState(0);
  const [text, setText] = useState('');
  const [open, setOpen] = useState<Entry | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const touch = useRef<{ x: number; y: number } | null>(null);
  const [y, m] = fromKey(k);
  const { weekStart } = calPrefs();

  const move = (to: number, pick?: number) => {
    if (to !== k) {
      const d = to > k ? 1 : -1;
      setLeaving({ k, dir: d });
      setDir(d);
      setK(to);
      clearTimeout(timer.current);
      timer.current = setTimeout(() => setLeaving(null), EASE_MS);
    }
    if (pick != null) setSel(pick);
  };
  const shift = (n: number) => move(k + n);
  const goToday = () => {
    const t = new Date();
    move(monthKey(t.getFullYear(), t.getMonth()), startOfDay(+t));
  };
  const pick = (d: number) => {
    const dt = new Date(d);
    move(monthKey(dt.getFullYear(), dt.getMonth()), d);
  };

  // Midnight: today's ring moves on its own.
  const [, tick] = useState(0);
  useEffect(() => {
    const ms = addDays(startOfDay(Date.now()), 1) - Date.now() + 500;
    const t = setTimeout(() => tick((v) => v + 1), ms);
    return () => clearTimeout(t);
  });

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement)?.closest('input,textarea,select')) return;
      if (e.key === 'ArrowLeft') shift(-1);
      else if (e.key === 'ArrowRight') shift(1);
      else if (e.key === 't') goToday();
    };
    addEventListener('keydown', onKey);
    return () => removeEventListener('keydown', onKey);
  });
  useEffect(() => () => clearTimeout(timer.current), []);

  const weekdays = useMemo(
    () =>
      Array.from({ length: 7 }, (_, i) =>
        new Date(2023, 0, 1 + ((i + weekStart) % 7)).toLocaleDateString([], {
          weekday: 'short',
        }),
      ),
    [weekStart],
  );
  const dayList = entries(sel, addDays(sel, 1));
  const selDate = new Date(sel);
  const rel = Math.round((sel - startOfDay(Date.now())) / DAY);
  const dayTitle = rel === 0 ? 'Today' : rel === 1 ? 'Tomorrow' : rel === -1 ? 'Yesterday' : selDate.toLocaleDateString([], { weekday: 'long' });

  const add = (e: Event) => {
    e.preventDefault();
    const t = text.trim();
    if (!t) return;
    let due = new Date(sel).setHours(9, 0, 0, 0);
    if (due < Date.now()) due = Math.ceil((Date.now() + 30 * 60e3) / 36e5) * 36e5; // today, after 9: the next full hour
    put({ ...create('note', t), due });
    setText('');
  };

  return (
    <div class="page cal">
      <header class="cal-head">
        <h1 key={k} class={'cal-title' + (dir > 0 ? ' in-r' : dir < 0 ? ' in-l' : '')}>
          {new Date(y, m, 1).toLocaleDateString([], { month: 'long' })}
          <span class="faint"> {y}</span>
        </h1>
        <div class="grow" />
        <button class="icon" onClick={() => go('ramble')} aria-label="Ramble: say what's on your mind" title="Ramble">
          <Icon n="mic" />
        </button>
        <button class="icon" onClick={() => shift(-1)} aria-label="Previous month">
          <Icon n="back" />
        </button>
        <button class="today-btn" onClick={goToday} aria-label="Today" title="Today">
          <span />
        </button>
        <button class="icon" onClick={() => shift(1)} aria-label="Next month">
          <Icon n="next" />
        </button>
      </header>

      <div class="cweek">
        {weekdays.map((w) => (
          <span key={w}>{w}</span>
        ))}
      </div>

      <div
        class="cgrid-wrap"
        onTouchStart={(e) => (touch.current = { x: e.touches[0].clientX, y: e.touches[0].clientY })}
        onTouchEnd={(e) => {
          const s = touch.current;
          touch.current = null;
          if (!s) return;
          const dx = e.changedTouches[0].clientX - s.x;
          const dy = e.changedTouches[0].clientY - s.y;
          if (Math.abs(dx) > 50 && Math.abs(dx) > Math.abs(dy) * 1.5) shift(dx < 0 ? 1 : -1);
        }}
      >
        {leaving && <Grid key={'o' + leaving.k} k={leaving.k} sel={sel} cls={leaving.dir > 0 ? 'out-l' : 'out-r'} />}
        <Grid key={k} k={k} sel={sel} onPick={pick} cls={dir > 0 ? 'in-r' : dir < 0 ? 'in-l' : ''} />
      </div>

      <section class="agenda" key={sel}>
        <h2 class="agenda-title">
          <span>{dayTitle}</span>
          <span class="faint"> · {selDate.toLocaleDateString([], { day: 'numeric', month: 'long' })}</span>
        </h2>
        {dayList.length === 0 && <p class="faint agenda-empty">Nothing planned.</p>}
        {dayList.map((e, i) => (
          <div key={e.key} class={'arow ' + tone(e)} style={{ animationDelay: `${Math.min(i, 8) * 28}ms` }}>
            <span class="atime">{when(e, sel)}</span>
            {e.check ? (
              <input type="checkbox" onChange={() => withUndo(e.noteId!, `Ticked off ${e.title}`, () => toggleItem(e.noteId!, e.itemId!))} aria-label={`Done: ${e.title}`} />
            ) : (
              <span class={'amark ' + tone(e)} />
            )}
            {e.noteId ? (
              <>
                <a class="amain" href={`#/note/${e.noteId}`}>
                  <span>{e.title}</span>
                  {e.where && <span class="faint"> · {e.where}</span>}
                </a>
                {(() => {
                  const n = get(e.noteId!), it = e.itemId ? n?.items.find((i) => i.id === e.itemId) : undefined;
                  const src = it ?? n;
                  return src && <Links links={src.links} lead={src.lead} due={e.start} compact />;
                })()}
              </>
            ) : (
              <div
                class={'amain' + (e.detail ? ' two' : '')}
                role="button"
                tabIndex={0}
                onClick={() => setOpen(e)}
                onKeyDown={(k) => k.key === 'Enter' && setOpen(e)}
              >
                <span>{e.title}</span>
                <span class="faint"> · {[e.where, sourceName(e.src)].filter(Boolean).join(' · ')}</span>
                {e.detail && <span class="adetail">{e.detail.text}</span>}
              </div>
            )}
          </div>
        ))}
        <form class="capture cal-add" onSubmit={add}>
          <input
            ref={addInput}
            placeholder={`Add to ${rel === 0 ? 'today' : rel === 1 ? 'tomorrow' : selDate.toLocaleDateString([], { weekday: 'short', day: 'numeric', month: 'short' })}…`}
            value={text}
            onInput={(e) => setText((e.target as HTMLInputElement).value)}
          />
        </form>
      </section>

      {open && <EventSheet e={open} onClose={() => setOpen(null)} />}
    </div>
  );
}

/** A calendar event: when, where, and your notes on it. */
function EventSheet({ e, onClose }: { e: Entry; onClose: () => void }) {
  const d = e.detail && get(e.detail.noteId);
  const start = new Date(e.start);
  const time = e.allDay
    ? start.toLocaleDateString([], {
        weekday: 'long',
        day: 'numeric',
        month: 'long',
      })
    : `${start.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })} · ${hm(e.start)}–${hm(e.end)}`;
  const write = () => {
    const n =
      d ??
      put({
        ...create('note', e.title),
        event: { src: e.src, uid: e.uid ?? '', start: e.start, title: e.title },
      });
    onClose();
    go('note/' + n.id);
  };
  const body = d ? (d.type === 'note' ? d.body : d.items.map((i) => (i.done ? '✓ ' : '• ') + i.text).join('\n')).trim() : '';
  return (
    <Sheet onClose={onClose} class={'hl-' + hlOf(e.src)}>
      {(close) => (
        <>
          <h3>{e.title}</h3>
          <p class="sub">
            {time}
            {e.where && <> · {e.where}</>}
            <br />
            {sourceName(e.src)}
          </p>
          {body && <div class="evnote">{body}</div>}
          <div class="row end">
            {e.link && (
              <a class="ghost btn" href={e.link} target="_blank" rel="noreferrer">
                Open
              </a>
            )}
            <button class="ghost" onClick={write}>
              {d ? 'Edit notes' : 'Add notes'}
            </button>
            <button class="ghost faint" onClick={close}>
              Close
            </button>
          </div>
        </>
      )}
    </Sheet>
  );
}
