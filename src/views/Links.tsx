import type { Link } from '../store';
import { Icon } from '../icons';

/** Opens a link outside Memory: maps, the dialler, the browser. */
export function openLink(url: string) {
  window.open(url, '_blank', 'noopener');
}

/** What a task needs, as small tappable chips: "Directions · leave 2:35", "Call", "Tickets". */
export function Links({ links, lead, due, compact }: { links?: Link[]; lead?: number; due?: number; compact?: boolean }) {
  const leave = lead && due ? new Date(due - lead * 60e3).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }) : '';
  if (!links?.length && !leave) return null;
  const shown = compact ? (links ?? []).slice(0, 1) : (links ?? []);
  return (
    <span class={'links' + (compact ? ' compact' : '')}>
      {leave && !shown.some((l) => /maps|geo:/i.test(l.url)) && <span class="lchip quiet">Leave {leave}</span>}
      {shown.map((l) => (
        <button
          key={l.url}
          class="lchip"
          onClick={(e) => {
            e.preventDefault();
            e.stopPropagation();
            openLink(l.url);
          }}
          aria-label={`${l.label}${leave && /maps/i.test(l.url) ? `, leave at ${leave}` : ''}`}
        >
          <Icon n={/^tel:/i.test(l.url) ? 'phone' : /maps|geo:/i.test(l.url) ? 'nav' : 'link'} s={13} />
          {l.label}
          {leave && /maps|geo:/i.test(l.url) && <span class="faint"> · {leave}</span>}
        </button>
      ))}
    </span>
  );
}
