import { useEffect, useRef, useState } from 'preact/hooks';
import { get, useNotes } from '../store';
import { useSettings } from '../settings';
import { ask, md, warmUp, type Msg } from '../gemini';
import { revert, type Undo } from '../actions';
import { Icon } from '../icons';
import { aboutText, assistantEvents, assistantExec } from '../assistant';

// Module-level so the conversation survives switching tabs (but not app restarts).
let chat: Msg[] = [];
let scope = '';

export function AI() {
  const notes = useNotes();
  const s = useSettings();
  const [msgs, setMsgs] = useState(chat);
  const [sc, setSc] = useState(scope);
  const [q, setQ] = useState('');
  const [err, setErr] = useState('');
  const ctl = useRef<AbortController | null>(null);
  const end = useRef<HTMLDivElement>(null);

  useEffect(() => warmUp(), []);
  useEffect(() => void (chat = msgs), [msgs]);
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
    const history: Msg[] = [...msgs, { role: 'user', text }];
    const acts: string[] = [];
    const undo: Undo = {};
    const reply = (t: string): Msg => ({ role: 'model', text: t, ...(acts.length && { acts: [...acts], undo }) });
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

  return (
    <div class="page ai">
      <div class="row">
        <select value={sc} onChange={(e) => setSc((e.target as HTMLSelectElement).value)}>
          <option value="">All notes ({notes.length})</option>
          {notes.map((n) => (
            <option key={n.id} value={n.id}>
              {n.title || 'Untitled'}
            </option>
          ))}
        </select>
        <div class="grow" />
        {msgs.length > 0 && (
          <button class="ghost faint" onClick={() => (ctl.current?.abort(), setMsgs([]))}>
            Clear
          </button>
        )}
      </div>

      <div class="msgs">
        {!msgs.length && (
          <div class="ai-start">
            <p class="empty">Your assistant knows your notes, calendars and what you've told it about you. Ask anything, or tell it what to do.</p>
            <div class="chips">
              {['Plan my day', "What's coming up this week?", "What have I forgotten?", 'Find time for the gym this week', 'What do you know about me?'].map((t) => (
                <button key={t} class="chip" onClick={() => send(t)}>
                  {t}
                </button>
              ))}
            </div>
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
                    <div key={k}>✓ {a}</div>
                  ))}
                  {!busy || i < msgs.length - 1 ? (
                    <button class="ghost faint" onClick={() => toggleUndo(i)}>
                      {m.undone ? 'Redo' : 'Undo'}
                    </button>
                  ) : null}
                </div>
              )}
              {(m.text || !m.acts) && <div dangerouslySetInnerHTML={{ __html: m.text ? md(m.text) : '<span class="faint">…</span>' }} />}
            </div>
          ),
        )}
        {err && <div class="msg err">{err}</div>}
        <div ref={end} />
      </div>

      <form
        class="ask"
        onSubmit={(e) => {
          e.preventDefault();
          send();
        }}
      >
        <textarea
          rows={1}
          placeholder="Ask or tell me what to do…"
          value={q}
          onInput={(e) => setQ((e.target as HTMLTextAreaElement).value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
              e.preventDefault();
              send();
            }
          }}
        />
        {busy ? (
          <button type="button" class="icon" onClick={() => ctl.current?.abort()} aria-label="Stop">
            <Icon n="stop" />
          </button>
        ) : (
          <button class="icon" disabled={!q.trim()} aria-label="Send">
            <Icon n="send" />
          </button>
        )}
      </form>
    </div>
  );
}
