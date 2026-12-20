import { all, get, put, subscribe, toggleItem, type Link, type Note } from './store';
import { fmtDue, nextAfter, occurrences } from './time';
import { chromeExt, native } from './native';
import { isMaps } from './views/Links';
import { go } from './router';
import { settings, subscribeSettings } from './settings';
import { entries as calEntries, sourceName, subscribeCal } from './cal';

/*
 * Reminders that help instead of just buzzing:
 * - each one says when and what it belongs to ("3:00 PM · Things to print")
 * - Done and "In 1 hour" right on the notification, plus Directions when the task has a place
 * - a heads-up before timed things ("In 10 min"), or "Leave now" when the task has a travel time
 * - a short morning summary of the day, and calendar events too (both can be turned off)
 */

interface Entry {
  id: number;
  title: string;
  body: string;
  at: number;
  noteId?: string;
  itemId?: string;
  kind: 'task' | 'go' | 'note' | 'info';
  nav?: string;
}

const MAX = 120;
const HOUR = 36e5;
let timers: ReturnType<typeof setTimeout>[] = [];
let pending: ReturnType<typeof setTimeout> | undefined;

function hash(s: string) {
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (Math.imul(31, h) + s.charCodeAt(i)) | 0;
  return (h & 0x7fffffff) || 1;
}

const time = (t: number) => new Date(t).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
const directions = (links?: Link[]) => links?.find((l) => isMaps(l.url))?.url;

function forTask(out: Entry[], key: string, text: string, from: string, due: number, repeat: Note['repeat'], slot: Note['slot'], lead: number | undefined, links: Link[] | undefined, noteId: string, itemId?: string, check = false) {
  const nav = directions(links);
  const ahead = settings().notifyAhead ?? 10;
  occurrences(due, repeat, repeat ? 6 : 1).forEach((at, k) => {
    const kind = nav ? 'go' : check || itemId ? 'task' : 'note';
    out.push({ id: hash(`${key}:${k}`), title: text, body: [slot ? fmtDue(at, slot) : time(at), from].filter(Boolean).join(' · '), at, noteId, itemId, kind, nav });
    // the heads-up: travel time when there is one, else the general setting (exact times only)
    const before = lead ?? (slot ? 0 : ahead);
    if (before > 0 && at - before * 60e3 > Date.now())
      out.push({
        id: hash(`${key}:${k}:ahead`),
        title: lead && nav ? `Leave now · ${text}` : `In ${before < 60 ? before + ' min' : Math.round(before / 60) + ' h'} · ${text}`,
        body: [time(at), from].filter(Boolean).join(' · '),
        at: at - before * 60e3,
        noteId,
        itemId,
        kind: nav ? 'go' : 'info',
        nav,
      });
  });
}

function entries(): Entry[] {
  const out: Entry[] = [];
  const s = settings();
  for (const n of all()) {
    if (n.deleted) continue;
    const title = n.title || 'Untitled';
    if (n.due) forTask(out, n.id, title, '', n.due, n.repeat, n.slot, n.lead, n.links, n.id);
    for (const it of n.items)
      if (it.due && !it.done) forTask(out, `${n.id}:${it.id}`, it.text || 'Reminder', title, it.due, it.repeat, it.slot, it.lead, it.links, n.id, it.id, n.type === 'check');
  }
  const now = Date.now();
  // calendar events: a heads-up before each timed one in the next week
  if (s.notifyEvents !== false) {
    const ahead = s.notifyAhead || 10;
    for (const e of calEntries(now, now + 7 * 24 * HOUR))
      if (e.src !== 'memory' && !e.allDay && e.start - ahead * 60e3 > now)
        out.push({ id: hash(`ev:${e.key}`), title: `In ${ahead} min · ${e.title}`, body: [time(e.start), e.where, sourceName(e.src)].filter(Boolean).join(' · '), at: e.start - ahead * 60e3, kind: 'info' });
  }
  // morning summary at 8:00 for the next week
  if (s.morningBrief !== false)
    for (let d = 0; d < 7; d++) {
      const day = new Date(now);
      day.setDate(day.getDate() + d);
      const at = day.setHours(8, 0, 0, 0);
      if (at <= now) continue;
      const list = calEntries(at - 8 * HOUR, at + 16 * HOUR).filter((e) => !(e.itemId && get(e.noteId!)?.items.find((i) => i.id === e.itemId)?.done));
      if (!list.length) continue;
      const first = list.find((e) => !e.allDay);
      out.push({
        id: hash(`brief:${new Date(at).toDateString()}`),
        title: `Today · ${list.length} thing${list.length === 1 ? '' : 's'}`,
        body: list
          .slice(0, 4)
          .map((e) => e.title)
          .join(', ') + (list.length > 4 ? '…' : '') + (first ? ` · first at ${time(first.start)}` : ''),
        at,
        kind: 'info',
      });
    }
  return out.filter((e) => e.at > now).sort((a, b) => a.at - b.at).slice(0, MAX);
}

let registered = false;
async function setup() {
  if (registered || !native) return;
  registered = true;
  const { LocalNotifications: L } = await import('@capacitor/local-notifications');
  try {
    await L.createChannel({ id: 'reminders', name: 'Reminders', description: 'When things are due, heads-ups and the morning summary', importance: 4, vibration: true });
  } catch {
    /* iOS / older Android */
  }
  await L.registerActionTypes({
    types: [
      { id: 'task', actions: [{ id: 'done', title: 'Done' }, { id: 'snooze', title: 'In 1 hour' }] },
      { id: 'go', actions: [{ id: 'nav', title: 'Directions', foreground: true }, { id: 'done', title: 'Done' }, { id: 'snooze', title: 'In 1 hour' }] },
      { id: 'note', actions: [{ id: 'snooze', title: 'In 1 hour' }] },
    ],
  });
}

async function apply() {
  const list = entries();
  if (chromeExt) {
    // Chromebook: the extension's background worker shows them, even with Memory's window closed.
    const { extSet } = await import('./chrome');
    await extSet({ reminders: list, remindersAt: Date.now() });
  } else if (native) {
    const { LocalNotifications: L } = await import('@capacitor/local-notifications');
    if ((await L.checkPermissions()).display !== 'granted') return;
    await setup();
    const p = await L.getPending();
    const keep = new Set(p.notifications.filter((n) => n.extra?.snoozed).map((n) => n.id));
    const drop = p.notifications.filter((n) => !keep.has(n.id));
    if (drop.length) await L.cancel({ notifications: drop.map((n) => ({ id: n.id })) });
    if (list.length)
      await L.schedule({
        notifications: list.map((e) => ({
          id: e.id,
          title: e.title,
          body: e.body,
          channelId: 'reminders',
          schedule: { at: new Date(e.at), allowWhileIdle: true },
          ...(e.kind !== 'info' && { actionTypeId: e.kind }),
          extra: { noteId: e.noteId, itemId: e.itemId, nav: e.nav },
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
            n.onclick = () => (focus(), e.noteId ? go('note/' + e.noteId) : go(''));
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
  if (chromeExt) return schedule(), true; // allowed by the extension itself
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

/** Done from a notification: ticks the item off (repeating ones move on), or clears a note's reminder. */
function markDone(noteId?: string, itemId?: string) {
  const n = noteId && get(noteId);
  if (!n) return;
  if (itemId) {
    const it = n.items.find((i) => i.id === itemId);
    if (it && !it.done) toggleItem(n.id, itemId);
  } else if (n.due) {
    if (n.repeat) put({ ...n, due: nextAfter(n.due, n.repeat, Date.now()) });
    else put({ ...n, due: undefined, slot: undefined });
  }
}

export async function startReminders() {
  subscribe(schedule);
  subscribeCal(schedule);
  subscribeSettings(schedule);
  schedule();
  if (chromeExt) import('./chrome').then(({ onExtActions }) => onExtActions((a) => a.type === 'done' && markDone(a.noteId, a.itemId)));
  if (native) {
    const { LocalNotifications: L } = await import('@capacitor/local-notifications');
    L.addListener('localNotificationActionPerformed', async (a) => {
      const x = a.notification.extra ?? {};
      if (a.actionId === 'done') return markDone(x.noteId, x.itemId);
      if (a.actionId === 'nav' && x.nav) return void window.open(x.nav, '_blank');
      if (a.actionId === 'snooze') {
        await L.schedule({
          notifications: [
            {
              id: hash(`snooze:${a.notification.id}:${Date.now()}`),
              title: a.notification.title,
              body: a.notification.body,
              channelId: 'reminders',
              schedule: { at: new Date(Date.now() + HOUR), allowWhileIdle: true },
              actionTypeId: a.notification.actionTypeId,
              extra: { ...x, snoozed: true },
            },
          ],
        });
        return;
      }
      go(x.noteId ? 'note/' + x.noteId : '');
    });
  }
}
