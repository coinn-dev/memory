import { useEffect, useRef, useState } from 'preact/hooks';
import { get, useNotes } from '../store';
import { useSettings } from '../settings';
import { ask, md, warmUp, type Msg } from '../gemini';
import { revert, type Undo } from '../actions';
import { Icon } from '../icons';
import { Sheet } from './Sheet';
import { aboutText, assistantEvents, assistantExec } from '../assistant';

/*
 * The conversation is kept (on this device only) so it carries on after switching tabs or restarting,
 * until New chat. Undo snapshots stay in memory: after a restart the actions show without Undo.
 */
const KEPT = 'memory.chat';
let chat: Msg[] = (() => {
  try {
    return JSON.parse(localStorage.getItem(KEPT) || '[]');
  } catch {
    return [];
  }
})();
let scope = '';
const keep = (m: Msg[]) => {
  try {
    localStorage.setItem(KEPT, JSON.stringify(m.slice(-60).map(({ undo, redo, ...rest }: any) => rest)));
  } catch {
    /* full: the chat just isn't kept */
  }
};

/** A reply's text, and the things they might say next (the <<a|b|c>> line), kept apart. */
export function splitReply(t: string): { text: string; next: string[] } {
  const i = t.indexOf('<<');
  if (i < 0) return { text: t, next: [] };
  const m = /<<([^>]*)>>?/.exec(t.slice(i));
  const next = (m?.[1] ?? '').split('|').map((x) => x.trim()).filter((x) => x && x.length < 60).slice(0, 3);
  return { text: t.slice(0, i).trimEnd(), next: /<<[^>]*>>/.test(t) ? next : [] };
}

export function AI() {
  const notes = useNotes();
  const s = useSettings();
  const [msgs, setMsgs] = useState(chat);
  const [sc, setSc] = useState(scope);
  const [q, setQ] = useState('');
  const [err, setErr] = useState('');
  const [picking, setPicking] = useState(false);
  const ctl = useRef<AbortController | null>(null);
  const end = useRef<HTMLDivElement>(null);

  useEffect(() => warmUp(), []);
  useEffect(() => void ((chat = msgs), !ctl.current && keep(msgs)), [msgs]);
  useEffect(() => void (scope = sc), [sc]);
  useEffect(() => end.current?.scrollIntoView({ block: 'end' }), [msgs]);
  useEffect(() => () => ctl.current?.abort(), []);

  if (!s.geminiKey)
    return (
      <div class="page">
        <p class="empty">
          Add your Gemini API key in <a href="#/settings">Settings</a> to use your assistant.
        </p>
      </div>
    );

  const send = async (said?: string) => {
    const text = (said ?? q).trim();
    if (!text || ctl.current) return;
    setQ('');
    setErr('');
    const ta = document.querySelector<HTMLTextAreaElement>('.ask textarea');
    if (ta) ta.style.height = '';
    const history: Msg[] = [...msgs, { role: 'user', text }];
    const acts: string[] = [];
    const undo: Undo = {};
    const reply = (t: string): Msg => {
      const { text, next } = splitReply(t);
      return { role: 'model', text, ...(next.length && { next }), ...(acts.length && { acts: [...acts], undo }) };
    };
    setMsgs([...history, reply('')]);
    ctl.current = new AbortController();
    const ctx = sc ? [get(sc)!].filter(Boolean) : notes;
    let last = '';
    const exec = assistantExec(s.geminiKey, s.model, ctl.current.signal, undo, acts, () => setMsgs([...history, reply(last)]));
    try {
      for await (const out of ask(s.geminiKey, s.model, ctx, history, ctl.current.signal, exec, sc ? '' : assistantEvents(), aboutText()))
        setMsgs([...history, reply((last = out))]);
    } catch (e: any) {
      if (e.name !== 'AbortError') {
        setErr(e.message || String(e));
        setMsgs((m) => (m.at(-1)?.text || m.at(-1)?.acts ? m : m.slice(0, -1)));
      }
    } finally {
      ctl.current = null;
      setMsgs((m) => [...m]);
    }
  };

  const toggleUndo = (i: number) => {
    const m = msgs[i];
    if (!m.undo) return;
    if (m.undone) {
      // redo: re-apply by swapping the snapshots back
      const now: Undo = {};
      for (const id of Object.keys(m.undo)) now[id] = get(id) ? structuredClone(get(id)!) : null;
      revert(m.redo!);
      setMsgs(msgs.map((x, k) => (k === i ? { ...x, undone: false, undo: now } : x)));
    } else {
      const redo: Undo = {};
      for (const id of Object.keys(m.undo)) redo[id] = get(id) ? structuredClone(get(id)!) : null;
      revert(m.undo);
      setMsgs(msgs.map((x, k) => (k === i ? { ...x, undone: true, redo } : x)));
    }
  };

  const busy = !!ctl.current;
  const scoped = sc ? get(sc) : undefined;
  const h = new Date().getHours();
  const hello = h < 5 ? 'Up late' : h < 12 ? 'Good morning' : h < 18 ? 'Good afternoon' : 'Good evening';
  const SUGGEST: [string, string][] = scoped
    ? [
        ['Summarise this', 'in a few lines'],
        ['What\'s left to do?', 'from this note'],
        ['Turn it into steps', 'with times'],
      ]
    : [
        ['Plan my day', 'from your calendar and notes'],
        ['What have I forgotten?', 'overdue and slipping'],
        ['Find time for the gym', 'this week'],
        ["What's coming up?", 'the next seven days'],
      ];

  return (
    <div class={'page ai' + (msgs.length ? ' talking' : '')}>
      <header class="ai-bar">
        <h1>Assistant</h1>
        <div class="grow" />
        {msgs.length > 0 && (
          <button class="icon" aria-label="New chat" title="New chat" onClick={() => (ctl.current?.abort(), setMsgs([]), setErr(''), localStorage.removeItem(KEPT))}>
            <Icon n="compose" />
          </button>
        )}
      </header>

      <div class="msgs" aria-live="polite">
        {!msgs.length && (
          <div class="ai-hello">
            <p class="ai-hi">{hello}</p>
            <p class="ai-q">{scoped ? `What about “${scoped.title || 'Untitled'}”?` : 'What can I help with?'}</p>
          </div>
        )}
        {msgs.map((m, i) =>
          m.role === 'user' ? (
            <div key={i} class="msg user">
              {m.text}
            </div>
          ) : (
            <div key={i} class="msg model">
              {m.acts && (
                <div class={'acts' + (m.undone ? ' undone' : '')}>
                  {m.acts.map((a, k) => (
                    <div key={k} class="act">
                      <Icon n="check" s={14} />
                      <span>{a}</span>
                    </div>
                  ))}
                  {(!busy || i < msgs.length - 1) && m.undo && (
                    <button class="act-undo" onClick={() => toggleUndo(i)}>
                      {m.undone ? 'Redo' : 'Undo'}
                    </button>
                  )}
                </div>
              )}
              {m.text ? <div class="md" dangerouslySetInnerHTML={{ __html: md(m.text) }} /> : !m.acts && <span class="thinking" aria-label="Thinking" />}
              {m.text && (!busy || i < msgs.length - 1) && (
                <button class="msg-tool" aria-label="Copy" title="Copy" onClick={() => navigator.clipboard?.writeText(m.text)}>
                  <Icon n="copy" s={16} />
                </button>
              )}
              {!busy && i === msgs.length - 1 && !!m.next?.length && (
                <div class="next" aria-label="Reply with">
                  {m.next!.map((t: string) => (
                    <button key={t} class="next-chip" onClick={() => send(t)}>
                      {t}
                    </button>
                  ))}
                </div>
              )}
            </div>
          ),
        )}
        {err && <div class="msg err">{err}</div>}
        <div ref={end} />
      </div>

      <div class="ai-foot">
        {!msgs.length && (
          <div class="suggest" aria-label="Suggestions">
            {SUGGEST.map(([t, sub]) => (
              <button key={t} class="sug" onClick={() => send(t)}>
                <span>{t}</span>
                <span class="faint">{sub}</span>
              </button>
            ))}
          </div>
        )}
        <form
          class="ask"
          onSubmit={(e) => {
            e.preventDefault();
            send();
          }}
        >
          <textarea
            rows={1}
            placeholder="Ask anything"
            aria-label="Message"
            value={q}
            onInput={(e) => {
              const ta = e.target as HTMLTextAreaElement;
              setQ(ta.value);
              ta.style.height = 'auto'; // grows with what you type, up to a few lines
              ta.style.height = Math.min(ta.scrollHeight, 160) + 'px';
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
                e.preventDefault();
                send();
              }
            }}
          />
          <div class="ask-row">
            <button type="button" class={'scope' + (sc ? ' on' : '')} onClick={() => setPicking(true)} aria-label="What the assistant looks at">
              {scoped ? scoped.title || 'Untitled' : 'All notes'}
              <Icon n="down" s={14} />
            </button>
            <div class="grow" />
            {busy ? (
              <button type="button" class="send" onClick={() => ctl.current?.abort()} aria-label="Stop">
                <Icon n="stop" s={16} />
              </button>
            ) : (
              <button class="send" disabled={!q.trim()} aria-label="Send">
                <Icon n="up" s={18} />
              </button>
            )}
          </div>
        </form>
      </div>

      {picking && (
        <Sheet onClose={() => setPicking(false)}>
          {(close) => (
            <div class="scope-pick">
              <h3>Look at</h3>
              <button class={'scope-opt' + (!sc ? ' on' : '')} onClick={() => (setSc(''), close())}>
                <span>All notes and calendars</span>
                {!sc && <Icon n="check" s={16} />}
              </button>
              {notes.map((n) => (
                <button key={n.id} class={'scope-opt' + (sc === n.id ? ' on' : '')} onClick={() => (setSc(n.id), close())}>
                  <span>{n.title || 'Untitled'}</span>
                  {sc === n.id && <Icon n="check" s={16} />}
                </button>
              ))}
            </div>
          )}
        </Sheet>
      )}
    </div>
  );
}
