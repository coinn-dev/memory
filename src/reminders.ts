import { all, subscribe } from './store';
import { occurrences } from './time';
import { native } from './native';
import { go } from './router';

interface Entry {
  id: number;
  title: string;
  body: string;
  at: number;
  noteId: string;
}

const MAX = 60;
let timers: ReturnType<typeof setTimeout>[] = [];
let pending: ReturnType<typeof setTimeout> | undefined;

function hash(s: string) {
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (Math.imul(31, h) + s.charCodeAt(i)) | 0;
  return (h & 0x7fffffff) || 1;
}

function entries(): Entry[] {
  const out: Entry[] = [];
  for (const n of all()) {
    const title = n.title || 'Untitled';
    if (n.due)
      occurrences(n.due, n.repeat, n.repeat ? 6 : 1).forEach((at, k) =>
        out.push({ id: hash(`${n.id}:${k}`), title, body: n.body.slice(0, 120) || 'Reminder', at, noteId: n.id }),
      );
    for (const it of n.items)
      if (it.due && !it.done)
        occurrences(it.due, it.repeat, it.repeat ? 6 : 1).forEach((at, k) =>
          out.push({ id: hash(`${n.id}:${it.id}:${k}`), title: it.text || 'Reminder', body: title, at, noteId: n.id }),
        );
  }
  return out.sort((a, b) => a.at - b.at).slice(0, MAX);
}

async function apply() {
  const list = entries();
  if (native) {
    const { LocalNotifications: L } = await import('@capacitor/local-notifications');
    if ((await L.checkPermissions()).display !== 'granted') return;
    const p = await L.getPending();
    if (p.notifications.length) await L.cancel({ notifications: p.notifications.map((n) => ({ id: n.id })) });
    if (list.length)
      await L.schedule({
        notifications: list.map((e) => ({
          id: e.id,
          title: e.title,
          body: e.body,
          schedule: { at: new Date(e.at), allowWhileIdle: true },
          extra: { noteId: e.noteId },
        })),
      });
  } else {
    timers.forEach(clearTimeout);
    timers = list
      .filter((e) => e.at - Date.now() < 2 ** 31 - 1)
      .map((e) =>
        setTimeout(() => {
          if (Notification?.permission === 'granted') {
            const n = new Notification(e.title, { body: e.body, icon: './icon.svg', tag: String(e.id) });
            n.onclick = () => (focus(), go('note/' + e.noteId));
          }
        }, e.at - Date.now()),
      );
  }
}

export function schedule() {
  clearTimeout(pending);
  pending = setTimeout(() => apply().catch(() => {}), 800);
}

export async function requestNotify(): Promise<boolean> {
  if (native) {
    const { LocalNotifications: L } = await import('@capacitor/local-notifications');
    const ok = (await L.requestPermissions()).display === 'granted';
    if (ok) schedule();
    return ok;
  }
  if (!('Notification' in window)) return false;
  const ok = (await Notification.requestPermission()) === 'granted';
  if (ok) schedule();
  return ok;
}

export async function startReminders() {
  subscribe(schedule);
  schedule();
  if (native) {
    const { LocalNotifications: L } = await import('@capacitor/local-notifications');
    L.addListener('localNotificationActionPerformed', (a) => {
      const id = a.notification.extra?.noteId;
      if (id) go('note/' + id);
    });
  }
}
