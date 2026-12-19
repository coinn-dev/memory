import { get, put, type Note } from './store';

/*
 * A short "Done · Undo" bar after ticking off or deleting, instead of a confirm box or digging through
 * snapshots. Undo puts the note back exactly as it was.
 */
export interface Toast {
  id: number;
  msg: string;
  undo?: () => void;
}
let cur: Toast | null = null;
let n = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
const subs = new Set<(t: Toast | null) => void>();
export const onToast = (f: (t: Toast | null) => void) => (subs.add(f), () => void subs.delete(f));
export const toastNow = () => cur;

export function toast(msg: string, undo?: () => void, ms = 5000) {
  cur = { id: ++n, msg, undo };
  subs.forEach((f) => f(cur));
  clearTimeout(timer);
  timer = setTimeout(dismiss, ms);
}

export function dismiss() {
  cur = null;
  subs.forEach((f) => f(null));
}

/** Runs a change to one note and offers to undo it. */
export function withUndo(noteId: string, msg: string, change: () => void) {
  const before: Note | undefined = get(noteId) && structuredClone(get(noteId)!);
  change();
  if (before) toast(msg, () => put({ ...before }));
}
