import type { ComponentChildren } from 'preact';

/*
 * Settings grammar: a small heading, one card of rows, and an optional quiet note under it.
 * A row is a label (with an optional line of detail) on the left and its control on the right.
 */
export function Group({ title, foot, children }: { title: string; foot?: ComponentChildren; children: ComponentChildren }) {
  return (
    <section class="grp" aria-label={title}>
      <h2 class="grp-h">{title}</h2>
      <div class="card">{children}</div>
      {foot && <p class="grp-foot">{foot}</p>}
    </section>
  );
}

export function Row({ label, sub, bad, children, stack }: { label: ComponentChildren; sub?: ComponentChildren; bad?: boolean; children?: ComponentChildren; stack?: boolean }) {
  return (
    <div class={'srow' + (stack ? ' stack' : '')}>
      <div class="srow-l">
        <div class="srow-t">{label}</div>
        {sub && <div class={'srow-s' + (bad ? ' late' : '')}>{sub}</div>}
      </div>
      {children !== undefined && <div class="srow-r">{children}</div>}
    </div>
  );
}

/** A row that opens to show more rows (snapshots, the GitHub option). */
export function More({ label, sub, open, onToggle, children }: { label: string; sub?: string; open?: boolean; onToggle?: (e: Event) => void; children: ComponentChildren }) {
  return (
    <details class="srow-more" open={open} onToggle={onToggle}>
      <summary class="srow">
        <div class="srow-l">
          <div class="srow-t">{label}</div>
          {sub && <div class="srow-s">{sub}</div>}
        </div>
        <span class="chev" aria-hidden="true" />
      </summary>
      <div class="srow-body">{children}</div>
    </details>
  );
}
