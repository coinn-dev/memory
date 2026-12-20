import type { Link } from '../store';
import { Icon } from '../icons';

/** Only these kinds of link are ever opened: secure web pages, maps, phone numbers and email. */
const SAFE = /^(https:\/\/|tel:|mailto:|geo:)/i;

/** The website a link goes to ("ticketek.com.au"), shown on its chip so a link can't pretend to be another. */
export function site(url: string) {
  try {
    const u = new URL(url);
    return u.protocol === 'https:' ? u.hostname.replace(/^www\./, '') : '';
  } catch {
    return '';
  }
}

/** Real Google Maps directions (not just any address with "maps" in it). */
export function isMaps(url: string) {
  if (/^geo:/i.test(url)) return true;
  try {
    const u = new URL(url);
    return u.protocol === 'https:' && /^(www\.)?google\.[a-z.]+$|^maps\.google\.[a-z.]+$|^maps\.app\.goo\.gl$/.test(u.hostname) && /maps/.test(url);
  } catch {
    return false;
  }
}

/** Opens a link outside Memory: maps, the dialler, the browser. */
export function openLink(url: string) {
  if (!SAFE.test(url)) return;
  window.open(url, '_blank', 'noopener,noreferrer');
}

/** What a task needs, as small tappable chips: "Directions · leave 2:35", "Call", "Tickets". */
export function Links({ links, lead, due, compact }: { links?: Link[]; lead?: number; due?: number; compact?: boolean }) {
  const leave = lead && due ? new Date(due - lead * 60e3).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }) : '';
  if (!links?.length && !leave) return null;
  const shown = compact ? (links ?? []).slice(0, 1) : (links ?? []);
  return (
    <span class={'links' + (compact ? ' compact' : '')}>
      {leave && !shown.some((l) => isMaps(l.url)) && <span class="lchip quiet">Leave {leave}</span>}
      {shown.filter((l) => SAFE.test(l.url)).map((l) => (
        <button
          key={l.url}
          class="lchip"
          onClick={(e) => {
            e.preventDefault();
            e.stopPropagation();
            openLink(l.url);
          }}
          aria-label={`${l.label}${site(l.url) && !isMaps(l.url) ? `, opens ${site(l.url)}` : ''}${leave && isMaps(l.url) ? `, leave at ${leave}` : ''}`}
          title={site(l.url) ? `Opens ${site(l.url)}` : undefined}
        >
          <Icon n={/^tel:/i.test(l.url) ? 'phone' : isMaps(l.url) ? 'nav' : 'link'} s={13} />
          {l.label}
          {leave && isMaps(l.url) && <span class="faint"> · {leave}</span>}
          {!compact && site(l.url) && !isMaps(l.url) && <span class="faint"> · {site(l.url)}</span>}
        </button>
      ))}
    </span>
  );
}
