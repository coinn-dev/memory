import { zip } from './zip';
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

/** One Markdown file per note (works with Obsidian, Notion import, any editor), zipped. */
export function notesAsMarkdownZip(): Uint8Array {
  const d = (t: number) => new Date(t).toLocaleString('en-CA', { dateStyle: 'short', timeStyle: 'short' });
  const used = new Set<string>();
  const files = all().map((n) => {
    let base = (n.title || 'Untitled').replace(/[\\/:*?"<>|#^[\]]+/g, ' ').trim().slice(0, 80) || 'Untitled';
    let name = base, k = 2;
    while (used.has(name.toLowerCase())) name = `${base} ${k++}`;
    used.add(name.toLowerCase());
    const front = ['---', `created: ${d(n.updated)}`, n.due ? `due: ${d(n.due)}` : '', n.repeat ? `repeat: ${n.repeat}` : '', n.color && n.color !== 'ink' ? `color: ${n.color}` : '', n.pinned ? 'pinned: true' : '', '---'].filter(Boolean);
    const lines = n.items.filter((i) => i.text.trim()).map((i, x) =>
      (n.type === 'check' ? `- [${i.done ? 'x' : ' '}] ` : n.type === 'number' ? `${x + 1}. ` : '- ') + i.text + (i.due ? ` (${d(i.due)})` : ''),
    );
    return { name: `Memory/${name}.md`, text: [...front, '', `# ${n.title || 'Untitled'}`, '', n.body.trim(), ...lines, ''].join('\n') };
  });
  return zip(files);
}

/** Share sheet with a file. False when it isn't available. */
export async function shareFile(bytes: Uint8Array, name: string, mime: string): Promise<boolean> {
  if (!native) return false;
  try {
    let bin = '';
    for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    const { registerPlugin } = await import('@capacitor/core');
    await (registerPlugin('Diag') as any).shareFile({ name, data: btoa(bin), mime });
    return true;
  } catch {
    return false;
  }
}
