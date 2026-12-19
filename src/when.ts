import type { Slot } from './store';
import { SLOT_HOUR } from './store';

/*
 * Plain-language dates without the AI: "dentist tue 3pm", "call mum tomorrow morning", "bins every monday",
 * "pay rent 1st 9am", "gym in 2 days at 6". Finds the time words at the end (or start) of a line, takes them
 * out of the text, and gives back the time. Nothing matched = null, the text stays as typed.
 */
export interface When {
  text: string;
  due: number;
  slot?: Slot;
  repeat?: 'day' | 'week' | 'month';
}

const DAYS = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'];
const dayRe = '(sun|mon|tue|tues|wed|weds|thu|thur|thurs|fri|sat)(?:day|nesday|rsday|urday)?';
const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];

export function parseWhen(input: string, now = new Date()): When | null {
  let s = ' ' + input + ' ';
  const take = (re: RegExp): RegExpExecArray | null => {
    const m = re.exec(s);
    if (m) s = s.slice(0, m.index) + ' ' + s.slice(m.index + m[0].length);
    return m;
  };
  let date: Date | null = null;
  let hour: number | null = null;
  let min = 0;
  let slot: Slot | undefined;
  let repeat: When['repeat'];

  // repeats
  let m = take(/\s(?:every|each)\s+day\s/i) ?? take(/\sdaily\s/i);
  if (m) repeat = 'day';
  m = take(new RegExp(`\\s(?:every|each)\\s+${dayRe}\\s`, 'i'));
  if (m) {
    repeat = 'week';
    s = s + ' ' + m[1] + ' ';
  }
  if (take(/\s(?:weekly|every\s+week)\s/i)) repeat = 'week';
  if (take(/\s(?:monthly|every\s+month)\s/i)) repeat = 'month';

  // time: 3pm, 3:30pm, 15:00, at 6, noon, midnight
  m = take(/\s(?:at\s+)?(\d{1,2})(?::|\.)(\d\d)\s*(am|pm)?\s/i) ?? take(/\s(?:at\s+)?(\d{1,2})\s*(am|pm)\s/i);
  if (m) {
    const ampm = (m[3] ?? m[2])?.toLowerCase();
    hour = +m[1] % 24;
    min = m[3] !== undefined || /\d\d/.test(m[2] ?? '') ? +(m[2] ?? 0) : 0;
    if (/am|pm/i.test(m[2] ?? '')) min = 0;
    if (ampm === 'pm' && hour < 12) hour += 12;
    if (ampm === 'am' && hour === 12) hour = 0;
  } else if ((m = take(/\sat\s+(\d{1,2})\s/i))) {
    hour = +m[1];
    if (hour < 7) hour += 12; // "at 6" means the evening
  } else if (take(/\s(?:at\s+)?noon\s/i)) hour = 12;
  else if (take(/\s(?:at\s+)?midnight\s/i)) hour = 0;
  // slots
  if (hour === null) {
    if (take(/\s(?:this\s+|in\s+the\s+)?morning\s/i)) slot = 'morning';
    else if (take(/\s(?:this\s+|in\s+the\s+)?(?:afternoon|arvo)\s/i)) slot = 'afternoon';
    else if (take(/\s(?:this\s+|in\s+the\s+)?(?:evening|tonight)\s/i)) slot = 'evening';
  }

  // day
  const base = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  if (take(/\stoday\s/i)) date = base;
  else if (take(/\s(?:tomorrow|tmrw|tmr)\s/i)) date = new Date(+base + 864e5);
  else if ((m = take(/\sin\s+(\d+)\s+(day|week)s?\s/i))) date = new Date(+base + +m[1] * (m[2].toLowerCase() === 'week' ? 7 : 1) * 864e5);
  else if ((m = take(new RegExp(`\\s(?:next\\s+|on\\s+|this\\s+)?${dayRe}\\s`, 'i')))) {
    const want = DAYS.indexOf(m[1].slice(0, 3).toLowerCase());
    let diff = (want - base.getDay() + 7) % 7;
    if (diff === 0) diff = 7;
    date = new Date(+base + diff * 864e5);
  } else if ((m = take(new RegExp(`\\s(\\d{1,2})(?:st|nd|rd|th)?\\s+(${MONTHS.join('|')})[a-z]*\\s`, 'i'))) || (m = take(new RegExp(`\\s(${MONTHS.join('|')})[a-z]*\\s+(\\d{1,2})(?:st|nd|rd|th)?\\s`, 'i')))) {
    const a = m[1], b = m[2];
    const day = /\d/.test(a) ? +a : +b;
    const mon = MONTHS.indexOf((/\d/.test(a) ? b : a).slice(0, 3).toLowerCase());
    date = new Date(base.getFullYear(), mon, day);
    if (+date < +base) date.setFullYear(date.getFullYear() + 1);
  } else if ((m = take(/\s(?:on\s+the\s+)?(\d{1,2})(st|nd|rd|th)\s/i))) {
    date = new Date(base.getFullYear(), base.getMonth(), +m[1]);
    if (+date < +base) date.setMonth(date.getMonth() + 1);
  }

  if (!date && hour === null && !slot && !repeat) return null;
  if (!date) {
    date = base;
    // a time already gone today means tomorrow
    const h = hour ?? (slot ? SLOT_HOUR[slot] : 9);
    if (+new Date(+base).setHours(h, min) <= +now) date = new Date(+base + 864e5);
  }
  const d = new Date(date);
  d.setHours(hour ?? (slot ? SLOT_HOUR[slot] : 9), hour !== null ? min : 0, 0, 0);
  const text = s.replace(/\s+/g, ' ').replace(/\s(at|on|by)\s*$/i, '').trim();
  if (!text) return null; // only time words: leave it alone
  return { text, due: +d, ...(slot && { slot }), ...(repeat && { repeat }) };
}
