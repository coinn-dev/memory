import { all } from './store';
import { android as native } from './native'; // share sheet: Android plugin

/** All notes as plain Markdown: titles, text, checklists (ticked or not) and dates. */
export function notesAsText(): string {
  const d = (t: number) => new Date(t).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' });
  const out = [`# Memory notes`, `Exported ${d(Date.now())}`, ''];
  for (const n of all()) {
    out.push(`## ${n.title || 'Untitled'}`);
    const meta = [n.due && `Due ${d(n.due)}${n.repeat ? ` (every ${n.repeat})` : ''}`, n.pinned && 'Pinned', n.spare && 'Spare'].filter(Boolean);
    if (meta.length) out.push(`_${meta.join(' · ')}_`);
    if (n.body.trim()) out.push('', n.body.trim());
    for (const it of n.items) if (it.text.trim()) out.push(`- [${it.done ? 'x' : ' '}] ${it.text}${it.due ? ` (${d(it.due)})` : ''}`);
    out.push('');
  }
  return out.join('\n');
}

/** Android's share sheet (save to Files, Drive, email…). False when it isn't available. */
export async function shareText(text: string, name: string): Promise<boolean> {
  if (!native) return false;
  try {
    const { registerPlugin } = await import('@capacitor/core');
    await (registerPlugin('Diag') as any).share({ text, title: name });
    return true;
  } catch {
    return false;
  }
}
