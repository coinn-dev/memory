import { colorOf, type Note, type Repeat, type Slot } from './store';
import { toLocalInput } from './time';
import type { Undo } from './actions';

const BASE = 'https://generativelanguage.googleapis.com/v1beta';

export interface Msg {
  role: 'user' | 'model';
  text: string;
  /** Changes the AI made in this reply, and how to undo them. */
  acts?: string[];
  undo?: Undo;
  redo?: Undo;
  undone?: boolean;
}

async function fail(r: Response): Promise<never> {
  let m = `${r.status}`;
  try {
    m = (await r.json()).error?.message ?? m;
  } catch {}
  throw new Error(m);
}

export async function listModels(key: string): Promise<string[]> {
  const r = await fetch(`${BASE}/models?pageSize=1000`, { headers: { 'x-goog-api-key': key } });
  if (!r.ok) await fail(r);
  const j = await r.json();
  return (j.models ?? [])
    .filter((m: any) => m.supportedGenerationMethods?.includes('generateContent'))
    .map((m: any) => String(m.name).replace('models/', ''))
    .filter((n: string) => n.startsWith('gemini'))
    .sort();
}

const repeatLabel = { '': '', day: ', daily', week: ', weekly', month: ', monthly' };
const wd = (t: number) => new Date(t).toLocaleDateString('en', { weekday: 'short' });
/** Exact local time the model can read and write back: 2026-12-07T09:00 Mon */
const due = (t: number, r?: Repeat, sl?: Slot) => `due ${sl ? toLocalInput(t).slice(0, 10) + ' ' + sl : toLocalInput(t)} ${wd(t)}${repeatLabel[r ?? '']}`;

/** Notes as text for the model, with ids so it can edit them. */
export function notesToText(notes: Note[]): string {
  return notes
    .map((n) => {
      const c = colorOf(n);
      const meta = [
        n.type,
        n.due && due(n.due, n.repeat, n.slot),
        n.pinned && 'pinned',
        c === 'red' && 'important',
        c !== 'ink' && c !== 'red' && `colour ${c}`,
        n.spare && 'spare',
        n.event && `notes for event "${n.event.title}" ${toLocalInput(n.event.start)}`,
        n.lead && `leave ${n.lead} min before`,
        n.links?.length && 'links: ' + n.links.map((l) => l.label).join(', '),
      ]
        .filter(Boolean)
        .join(', ');
      const head = `## ${n.title || 'Untitled'} [${meta}] (id:${n.id})`;
      const lines = n.items.map((it, i) => {
        const mark = n.type === 'check' ? (it.done ? '[x] ' : '[ ] ') : n.type === 'number' ? `${i + 1}. ` : '- ';
        const extra = [it.lead && `leave ${it.lead} min before`, it.links?.length && 'links: ' + it.links.map((l) => l.label).join(', ')].filter(Boolean).join('; ');
        return `${mark}${it.text}${it.due ? ` (${due(it.due, it.repeat, it.slot)})` : ''}${extra ? ` [${extra}]` : ''} (id:${it.id})`;
      });
      return [head, n.body, ...lines].filter(Boolean).join('\n');
    })
    .join('\n\n');
}

const S = (description: string, extra = {}) => ({ type: 'STRING', description, ...extra });
const DUE = S('Local time "YYYY-MM-DDTHH:MM". Empty string clears it.');
const REPEAT = S('Repeat for the due time.', { enum: ['none', 'day', 'week', 'month'] });
const SLOT = S('Rough time of day instead of an exact time (keeps the date of due). "none" = exact time.', { enum: ['none', 'morning', 'afternoon', 'evening'] });
const COLOR = S('Dot colour on the calendar, wallpaper and widget. red = important. Use colours to group (e.g. work, family, health).', {
  enum: ['ink', 'red', 'indigo', 'gold', 'green', 'teal', 'plum'],
});
const SPARE = { type: 'BOOLEAN', description: 'On the Spare list: undated "someday" ideas and to-dos, shown on the wallpaper and widget' };
const EVENT = S('Attach this note to a calendar event as its details: the event: key from <calendar>. Empty string detaches.');
const TYPE = S('note = plain text body; check = checklist; bullet / number = lists.', { enum: ['note', 'check', 'bullet', 'number'] });
const LINKS = {
  type: 'ARRAY',
  description:
    'What this task needs, as tappable links (replaces existing ones; [] clears). Directions: https://www.google.com/maps/dir/?api=1&destination=<url-encoded place>&travelmode=driving|transit|walking. ' +
    'Also a booking or ticket page, a phone number as tel:+61…, a website, a search. Short labels like "Directions", "Call", "Tickets".',
  items: { type: 'OBJECT', properties: { label: S('Short label'), url: S('https:, tel: or mailto: link') }, required: ['label', 'url'] },
};
const LEAD = { type: 'INTEGER', description: 'Remind this many minutes before the due time: travel time plus a margin when going somewhere, or time to get ready. 0 clears.' };
const item = (patch: boolean) => ({
  type: 'OBJECT',
  properties: {
    ...(patch && {
      id: S('Existing item id to change. Omit to append a new item.'),
      remove: { type: 'BOOLEAN', description: 'Delete this item.' },
    }),
    text: S('Item text'),
    done: { type: 'BOOLEAN' },
    due: DUE,
    repeat: REPEAT,
    slot: SLOT,
    links: LINKS,
    leave_minutes: LEAD,
  },
});

export const TOOLS = [
  {
    functionDeclarations: [
      {
        name: 'create_note',
        description: 'Create a new note or list.',
        parameters: {
          type: 'OBJECT',
          properties: {
            title: S('Title'),
            type: TYPE,
            body: S('Text body (type "note")'),
            items: { type: 'ARRAY', items: item(false), description: 'List items (list types)' },
            due: DUE,
            repeat: REPEAT,
            slot: SLOT,
            pinned: { type: 'BOOLEAN' },
            important: { type: 'BOOLEAN', description: 'Important or urgent: shown with a red dot' },
            color: COLOR,
            spare: SPARE,
            event: EVENT,
            links: LINKS,
            leave_minutes: LEAD,
          },
          required: ['title'],
        },
      },
      {
        name: 'update_note',
        description:
          'Change a note: only the fields you pass change. Use for editing, renaming, rescheduling, checking items off, ' +
          'adding / editing / removing items, pinning, or switching type (content converts).',
        parameters: {
          type: 'OBJECT',
          properties: {
            id: S('Note id'),
            title: S('New title'),
            type: TYPE,
            body: S('New full text body (replaces it)'),
            items: { type: 'ARRAY', items: item(true), description: 'Item changes, applied in order' },
            due: DUE,
            repeat: REPEAT,
            slot: SLOT,
            pinned: { type: 'BOOLEAN' },
            important: { type: 'BOOLEAN', description: 'Important or urgent: shown with a red dot' },
            color: COLOR,
            spare: SPARE,
            event: EVENT,
            links: LINKS,
            leave_minutes: LEAD,
          },
          required: ['id'],
        },
      },
      {
        name: 'delete_note',
        description: 'Delete a note.',
        parameters: { type: 'OBJECT', properties: { id: S('Note id') }, required: ['id'] },
      },
      {
        name: 'remember',
        description:
          'Save a lasting fact about the user to their "About me" note: routines, people in their life, likes and dislikes, ' +
          'goals, how they want things done. One short fact per call. Not for tasks (use notes for those).',
        parameters: { type: 'OBJECT', properties: { fact: S('The fact, short, in third person ("Goes to the gym Tue and Thu evenings")') }, required: ['fact'] },
      },
      {
        name: 'forget',
        description: 'Remove facts from "About me" that are wrong or out of date.',
        parameters: { type: 'OBJECT', properties: { text: S('Words from the fact(s) to remove') }, required: ['text'] },
      },
      {
        name: 'free_time',
        description: 'Free gaps on a day, from their calendars and timed notes (between 7:00 and 22:00 unless told otherwise).',
        parameters: {
          type: 'OBJECT',
          properties: {
            date: S('YYYY-MM-DD'),
            min_minutes: { type: 'NUMBER', description: 'Shortest gap to list (default 30)' },
            from: S('HH:MM day start (default 07:00)'),
            to: S('HH:MM day end (default 22:00)'),
          },
          required: ['date'],
        },
      },
      {
        name: 'search_notes',
        description:
          'Find notes and items by words, including ticked-off items and long notes, with their full text. ' +
          'Use when the user asks what they wrote, saved or planned about something.',
        parameters: { type: 'OBJECT', properties: { query: S('Words to look for (any of them)') }, required: ['query'] },
      },
      {
        name: 'calendar',
        description: 'Calendar events and timed notes between two dates (any range, past or future), e.g. to answer "what did I have on last Friday" or "what\'s on in March".',
        parameters: { type: 'OBJECT', properties: { from: S('YYYY-MM-DD'), to: S('YYYY-MM-DD (inclusive)') }, required: ['from', 'to'] },
      },
      {
        name: 'google_calendar',
        description:
          "Add, change or delete an event in the user's Google Calendar (only events marked [gcal:id] can be changed or deleted). " +
          'Use this when they ask to put something in their Google Calendar or to move or cancel an event there.',
        parameters: {
          type: 'OBJECT',
          properties: {
            action: { type: 'STRING', enum: ['add', 'update', 'delete'] },
            id: S('The gcal id, for update and delete'),
            title: S('Event title'),
            start: S('Local start, YYYY-MM-DDTHH:MM, or YYYY-MM-DD for all day'),
            end: S('Local end, same format (default: 1 hour, or the same day)'),
            all_day: { type: 'BOOLEAN' },
            where: S('Place or address'),
            details: S('Description'),
          },
          required: ['action'],
        },
      },
      {
        name: 'web_search',
        description: 'Search the web (Google) for current or factual information: opening hours, events, prices, news, how-tos, places.',
        parameters: { type: 'OBJECT', properties: { query: S('What to look up') }, required: ['query'] },
      },
    ],
  },
];

/** Runs one tool call (against the store, or a lookup); returns the response for the model. */
export type Exec = (name: string, args: any) => object | Promise<object>;

/** The user's "About me" note: lasting facts the assistant keeps. */
export const ABOUT_ID = 'about-me';

/**
 * The assistant's standing instructions, shared by chat and ramble.
 * `about` is the user's About me note as text; `events` the upcoming calendar.
 */
export function persona(notes: Note[], about: string, events: string): string {
  const now = new Date();
  return (
    `You are the user's own personal assistant, built into Memory, their notes, calendar and wallpaper app. ` +
    `You know their notes, their calendars and what they've told you about themselves. Be the assistant a busy person ` +
    `wishes they had: warm, sharp, proactive and brief.\n\n` +
    `How you work:\n` +
    `- Act, don't ask: when they ask for a change, make it with the tools (everything can be undone), then confirm in one short line. ` +
    `Only ask when something is genuinely ambiguous and a wrong guess would matter.\n` +
    `- Think ahead: spot clashes, overdue or forgotten things, tight days, missing prep (tickets, gifts, packing), and mention them briefly when relevant.\n` +
    `- Plan: when asked to plan a day or week, or to fit something in, check the calendar with free_time, place tasks in real gaps, ` +
    `respect their routines from About me, and split big tasks into small checklist steps with times.\n` +
    `- Remember: when they mention a lasting fact about themselves (routine, preference, person, goal), call remember quietly. ` +
    `If a fact changes, forget the old one and remember the new one. Use About me to personalise everything.\n` +
    `- Look things up: use web_search for anything current, local or factual you're not sure of. Say where it came from in a few words.\n` +
    `- Times: exact times as due; vague ones ("in the morning", "sometime tomorrow arvo", "tonight") as a slot: morning, afternoon or evening. Never schedule in the past.\n` +
    `- Colours: red = important/urgent. Use one colour per area of life consistently (look at how existing notes are coloured first).\n` +
    `- Spare: undated someday ideas and to-dos ("one day I should…") go on the Spare list (spare: true, no due).\n` +
    `- What a task needs: when a task means going somewhere, add a Directions link (from home, if About me says where that is) and set leave_minutes to a realistic travel time plus 10 minutes; ` +
    `use web_search for travel time when unsure. When a task needs a booking page, ticket, phone number, form or website, add it as a link; ` +
    `things to bring or buy become checklist items. Do this unasked when it clearly helps, and say what you added in a few words.\n` +
    `- Google Calendar: tasks and reminders go in Memory as notes. Use google_calendar only when they ask for their Google Calendar, or to move or cancel an event from it ([gcal:id]). ` +
    `Ask before deleting an event you weren't clearly told to delete.\n` +
    `- Event details: to note something about a calendar event (what to bring, address, prep), create a note with event set to that event's key.\n` +
    `- Style: short, plain, friendly. No ids, no markdown tables. Lists only when they help. Refer to notes by title.\n\n` +
    `Now: ${toLocalInput(+now)} ${now.toString()} (time zone ${Intl.DateTimeFormat().resolvedOptions().timeZone}).\n\n` +
    `<about_me>\n${about || '(nothing yet: learn about them as you go)'}\n</about_me>\n\n` +
    `<notes>\n${notesToText(notes.filter((n) => n.id !== ABOUT_ID)) || '(no notes yet)'}\n</notes>` +
    (events ? `\n\n<calendar>\n${events}\n</calendar>` : '')
  );
}

/** One web lookup through Gemini's Google Search grounding. */
export async function webSearch(key: string, model: string, query: string, signal: AbortSignal): Promise<object> {
  const r = await fetch(`${BASE}/models/${encodeURIComponent(model)}:generateContent`, {
    method: 'POST',
    signal,
    headers: { 'content-type': 'application/json', 'x-goog-api-key': key },
    body: JSON.stringify({
      contents: [{ role: 'user', parts: [{ text: query }] }],
      tools: [{ google_search: {} }],
      systemInstruction: { parts: [{ text: `Answer from a web search, concisely and factually. Today is ${new Date().toDateString()}.` }] },
    }),
  });
  if (!r.ok) await fail(r);
  const j = await r.json();
  const c = j.candidates?.[0];
  const answer = (c?.content?.parts ?? []).map((p: any) => p.text ?? '').join('').trim();
  const sources = (c?.groundingMetadata?.groundingChunks ?? [])
    .map((g: any) => g.web?.title)
    .filter(Boolean)
    .slice(0, 5);
  return { answer: answer || 'No results.', sources };
}

/**
 * Streams the answer; yields the accumulated text. When the model calls tools, `exec` applies them
 * and the results go back to the model, which then continues (up to a few rounds).
 */
export async function* ask(
  key: string,
  model: string,
  notes: Note[],
  history: Msg[],
  signal: AbortSignal,
  exec: Exec,
  events = '',
  about = '',
): AsyncGenerator<string> {
  const system = persona(notes, about, events);
  const contents: any[] = history.map((m) => ({
    role: m.role,
    parts: [{ text: [...(m.acts ?? []).map((a) => `(${m.undone ? 'undone: ' : ''}${a})`), m.text].filter(Boolean).join('\n') || '…' }],
  }));
  yield* converse(key, model, system, contents, signal, exec);
}

/** Verbatim transcript of a voice recording, streamed (no tools). */
export async function* transcribe(key: string, model: string, wavBase64: string, signal: AbortSignal): AsyncGenerator<string> {
  const system =
    'Transcribe the recording verbatim in the language spoken. Plain text only, no timestamps, no speaker labels, ' +
    'no commentary. Drop filler sounds (um, uh). If nothing intelligible is said, output nothing.';
  const contents = [{ role: 'user', parts: [{ inlineData: { mimeType: 'audio/wav', data: wavBase64 } }, { text: 'Transcribe this.' }] }];
  yield* converse(key, model, system, contents, signal, () => ({ error: 'no tools' }), false);
}

/**
 * The user talked freely ("ramble"); turn the transcript into notes and reminders with the same tools.
 * Yields the model's short reply as it streams.
 */
export async function* ramble(
  key: string,
  model: string,
  notes: Note[],
  transcript: string,
  signal: AbortSignal,
  exec: Exec,
  events = '',
  about = '',
): AsyncGenerator<string> {
  const system =
    persona(notes, about, events) +
    `\n\nRight now the user has just talked out loud, unstructured ("ramble"), about what is on their mind: things to do, remember, buy, plan or decide. ` +
    `You get the transcript. Capture every concrete task, reminder, appointment and idea with the tools, so nothing is forgotten:\n` +
    `- One clear, short title per task, in their words ("Call mum", "Book dentist").\n` +
    `- Exact times as due ("at 3" 15:00, "at lunch" 12:30, "after work" 17:30). Vague times as a slot on that day ` +
    `("tomorrow morning" → morning, "this arvo" → afternoon, "tonight" → evening, a bare day → morning of that day, "this weekend" → Saturday morning).\n` +
    `- repeat for anything recurring ("every Monday"). red/important for anything stressed as important, urgent or a must.\n` +
    `- Undated "someday" ideas go on the Spare list. Notes about a calendar event go onto that event (event key).\n` +
    `- Several things to buy or pack go in one checklist. If an existing note clearly fits (e.g. their shopping list), add items to it with update_note instead of creating a duplicate.\n` +
    `- If they mention a lasting fact about themselves, remember it.\n` +
    `- Make all the tool calls at once. Don't invent tasks, don't record filler or feelings as tasks, don't delete anything.\n` +
    `After the tool calls, reply with one or two short, friendly sentences that sum up what you saved and anything worth flagging (a clash, a tight day). No list, no ids. ` +
    `If nothing actionable was said, say so in one sentence and save nothing.`;
  const contents = [{ role: 'user', parts: [{ text: `<transcript>\n${transcript}\n</transcript>` }] }];
  yield* converse(key, model, system, contents, signal, exec);
}

/**
 * Streams the answer; yields the accumulated text. When the model calls tools, `exec` applies them
 * and the results go back to the model, which then continues (up to a few rounds).
 */
/**
 * Speed: Gemini "thinks" before answering by default, which is most of the wait for everyday requests.
 * Keep thinking to a minimum: Gemini 3 takes a level, 2.5 a token budget. A model that refuses the
 * setting is remembered and asked without it.
 */
const noThink = new Set<string>();
function thinking(model: string) {
  if (noThink.has(model) || /pro/.test(model)) return {};
  return /gemini-2\.5/.test(model) ? { thinkingConfig: { thinkingBudget: 0 } } : { thinkingConfig: { thinkingLevel: 'low' } };
}

/*
 * When a model hits its limit (429) or is overloaded (503), the next one answers instead: each model
 * has its own quota. A model at its limit rests for a minute, or until the daily reset when it says so.
 */
const BACKUPS = ['gemini-flash-latest', 'gemini-flash-lite-latest', 'gemini-2.5-flash', 'gemini-2.5-flash-lite'];
const resting = new Map<string, number>();
const nextPacificMidnight = () => {
  const now = new Date();
  const la = new Date(now.toLocaleString('en-US', { timeZone: 'America/Los_Angeles' }));
  const mid = new Date(la);
  mid.setHours(24, 0, 0, 0);
  return +now + (+mid - +la);
};
export const prettyModel = (m: string) =>
  m.replace(/^gemini-/, '').replace(/-latest$/, '').replace(/-/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());

/** The model that will answer: the chosen one unless it's resting, then the first backup that isn't. */
async function postAny(key: string, model: string, body: object, signal: AbortSignal): Promise<{ r: Response; used: string }> {
  const order = [model, ...BACKUPS.filter((m) => m !== model)];
  let last: Response | undefined;
  for (const m of order) {
    if ((resting.get(m) ?? 0) > Date.now()) continue;
    const r = await post(key, m, body, signal);
    if (r.status !== 429 && r.status !== 503 && !(r.status === 404 && m !== model)) return { r, used: m };
    if (r.status === 429) {
      const t = await r.clone().text();
      resting.set(m, /per ?day|daily|PerDay/i.test(t) ? nextPacificMidnight() : Date.now() + 60e3);
    } else if (r.status === 503) resting.set(m, Date.now() + 30e3);
    else resting.set(m, Date.now() + 864e5); // backup this key can't use
    last = r;
  }
  if (last) return { r: last, used: model };
  // everything is resting: ask the chosen model anyway (its error explains)
  return { r: await post(key, model, body, signal), used: model };
}

async function post(key: string, model: string, body: object, signal: AbortSignal): Promise<Response> {
  const go = (b: object) =>
    fetch(`${BASE}/models/${encodeURIComponent(model)}:streamGenerateContent?alt=sse`, {
      method: 'POST',
      signal,
      headers: { 'content-type': 'application/json', 'x-goog-api-key': key },
      body: JSON.stringify(b),
    });
  const gc = thinking(model);
  let r = await go({ ...body, generationConfig: gc });
  if (r.status === 400 && 'thinkingConfig' in gc) {
    const msg = await r.clone().text();
    if (/think/i.test(msg)) {
      noThink.add(model);
      r = await go(body);
    }
  }
  return r;
}

/** Opens the connection to Google early (when the AI tab opens), so the first answer starts sooner. */
export function warmUp() {
  fetch(BASE + '/models?pageSize=1', { method: 'HEAD', mode: 'no-cors' }).catch(() => {});
}

async function* converse(key: string, model: string, system: string, contents: any[], signal: AbortSignal, exec: Exec, tools = true): AsyncGenerator<string> {
  let out = '';
  let note = '';
  for (let round = 0; round < 6; round++) {
    const { r, used } = await postAny(key, model, { systemInstruction: { parts: [{ text: system }] }, contents, ...(tools && { tools: TOOLS }) }, signal);
    if (!r.ok) await fail(r);
    if (used !== model) {
      note = `\n\n(${prettyModel(used)} answered: ${prettyModel(model)} is at its limit for now)`;
      model = used; // finish the conversation on the same model
    }

    const reader = r.body!.getReader();
    const dec = new TextDecoder();
    const parts: any[] = []; // kept verbatim (incl. thought signatures) to send back with tool results
    let buf = '';
    let sep = out ? '\n\n' : '';
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      buf += dec.decode(value, { stream: true });
      const lines = buf.split('\n');
      buf = lines.pop()!;
      for (const l of lines) {
        if (!l.startsWith('data:')) continue;
        try {
          for (const p of JSON.parse(l.slice(5)).candidates?.[0]?.content?.parts ?? []) {
            parts.push(p);
            if (p.text && !p.thought) (out += sep + p.text), (sep = ''), yield out;
          }
        } catch {}
      }
    }

    const calls = parts.filter((p) => p.functionCall);
    if (!calls.length) {
      if (note) yield out + note;
      return;
    }
    const results: object[] = [];
    for (const { functionCall: c } of calls) {
      try {
        results.push(await exec(c.name, c.args ?? {}));
      } catch (e: any) {
        if (e?.name === 'AbortError') throw e;
        results.push({ error: e?.message || String(e) });
      }
    }
    contents.push({ role: 'model', parts });
    contents.push({
      role: 'user',
      parts: calls.map(({ functionCall: c }) => ({
        functionResponse: { name: c.name, ...(c.id && { id: c.id }), response: results.shift() },
      })),
    });
    yield out;
  }
}

/** Tiny, safe markdown → HTML (escape first, then a handful of rules). */
export function md(src: string): string {
  const esc = src.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  return esc
    .replace(/```[\w-]*\n?([\s\S]*?)```/g, (_, c) => `<pre>${c}</pre>`)
    .replace(/`([^`\n]+)`/g, '<code>$1</code>')
    .replace(/\*\*([^*\n]+)\*\*/g, '<b>$1</b>')
    .replace(/(^|\s)\*([^*\n]+)\*/g, '$1<i>$2</i>')
    .replace(/^#{1,6} (.*)$/gm, '<b>$1</b>')
    .replace(/^[*-] /gm, '• ');
}
