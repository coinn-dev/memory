import { useEffect, useRef, useState } from 'preact/hooks';
import { all } from '../store';
import { useSettings } from '../settings';
import { ramble, transcribe } from '../gemini';
import { revert, type Undo } from '../actions';
import { aboutText, assistantEvents, assistantExec } from '../assistant';
import { base64, record, type Recording } from '../voice';
import { Icon } from '../icons';
import { go } from '../router';

type Phase = 'start' | 'listening' | 'hearing' | 'saving' | 'done' | 'error';

const mmss = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;

const leavePage = () => (history.length > 1 ? history.back() : go('calendar'));

/**
 * Talk freely; Gemini turns it into notes and reminders. As a page (#/ramble) it listens until Done. With
 * `held`, it's the walkie-talkie from the red button: it listens while the button is held and sends when
 * it's let go (the button fires 'ramble-release', or 'ramble-cancel' when you slide off it).
 */
export function Ramble({ held, onClose }: { held?: boolean; onClose?: () => void } = {}) {
  const s = useSettings();
  const leave = onClose ?? leavePage;
  const [phase, setPhase] = useState<Phase>('start');
  const [secs, setSecs] = useState(0);
  const [heard, setHeard] = useState('');
  const [reply, setReply] = useState('');
  const [acts, setActs] = useState<string[]>([]);
  const [undone, setUndone] = useState(false);
  const [err, setErr] = useState('');
  const rec = useRef<Recording | null>(null);
  const orb = useRef<HTMLDivElement>(null);
  const undo = useRef<Undo>({});
  const ctl = useRef<AbortController | null>(null);
  const released = useRef(false);
  const [holding, setHolding] = useState(!!held); // after the first round, Again works by tapping

  const start = async () => {
    setErr('');
    setHeard('');
    setReply('');
    setActs([]);
    setUndone(false);
    undo.current = {};
    setPhase('start');
    try {
      rec.current = await record(() => finish());
      setPhase('listening');
      if (released.current) finish(); // let go before the mic was ready
    } catch (e: any) {
      setErr(e.message || String(e));
      setPhase('error');
    }
  };

  const finish = async () => {
    const r = rec.current;
    if (!r) return;
    rec.current = null;
    if (r.seconds() < 1) {
      r.cancel();
      setErr("That was too short. Hold on a little longer and say what's on your mind.");
      setPhase('error');
      return;
    }
    setPhase('hearing');
    ctl.current = new AbortController();
    try {
      const audio = await base64(await r.stop());
      let text = '';
      for await (const t of transcribe(s.geminiKey, s.model, audio, ctl.current.signal)) setHeard((text = t));
      if (!text.trim()) {
        setReply("I couldn't make out any words. Try again a little closer to the mic.");
        setPhase('done');
        return;
      }
      setPhase('saving');
      const done: string[] = [];
      const exec = assistantExec(s.geminiKey, s.model, ctl.current.signal, undo.current, done, () => setActs([...done]));
      for await (const out of ramble(s.geminiKey, s.model, all(), text, ctl.current.signal, exec, assistantEvents(), aboutText()))
        setReply(out);
      setPhase('done');
    } catch (e: any) {
      if (e.name === 'AbortError') return;
      setErr(e.message || String(e));
      setPhase('error');
    } finally {
      ctl.current = null;
    }
  };

  const close = () => {
    rec.current?.cancel();
    rec.current = null;
    ctl.current?.abort();
    leave();
  };

  // Held: let go to send, slide away to cancel.
  useEffect(() => {
    if (!held) return;
    const up = () => {
      if (released.current) return;
      released.current = true;
      finish();
    };
    const cancel = () => close();
    addEventListener('ramble-release', up);
    addEventListener('ramble-cancel', cancel);
    return () => (removeEventListener('ramble-release', up), removeEventListener('ramble-cancel', cancel));
  }, []);

  // Start listening right away.
  useEffect(() => {
    if (s.geminiKey) start();
    return () => {
      rec.current?.cancel();
      ctl.current?.abort();
    };
  }, []);

  // The orb follows your voice.
  useEffect(() => {
    if (phase !== 'listening') {
      orb.current?.style.removeProperty('--lvl');
      document.documentElement.style.removeProperty('--mic');
      return;
    }
    let raf = 0;
    let last = 0;
    const frame = (t: number) => {
      const r = rec.current;
      if (r) {
        orb.current?.style.setProperty('--lvl', String(1 + r.level() * 0.55));
        document.documentElement.style.setProperty('--mic', r.level().toFixed(3)); // the red button follows your voice too
        if (t - last > 250) setSecs(r.seconds()), (last = t);
      }
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [phase]);

  if (!s.geminiKey)
    return (
      <div class="ramble">
        <div class="ramble-top">
          <button class="icon" onClick={leave} aria-label="Close">
            <Icon n="x" />
          </button>
        </div>
        <div class="ramble-mid">
          <p class="empty">
            Ramble needs your Gemini API key. Add it in <a href="#/settings">Settings</a>.
          </p>
        </div>
        <div />
      </div>
    );

  const cls = phase === 'listening' ? 'listening' : phase === 'hearing' || phase === 'saving' ? 'thinking' : phase === 'done' ? 'done' : '';

  return (
    <div class={'ramble ' + cls}>
      <div class="ramble-top">
        <button class="icon" onClick={close} aria-label="Close">
          <Icon n="x" />
        </button>
      </div>

      <div class="ramble-mid">
        {phase !== 'done' && phase !== 'error' && (
          <div class="orb-wrap" aria-hidden="true">
            <span class="orb-ring" />
            <span class="orb-ring b" />
            <div class="orb" ref={orb} />
          </div>
        )}

        <div class="ramble-state" aria-live="polite">
          {phase === 'start' && <b>Starting the mic…</b>}
          {phase === 'listening' && (
            <>
              <b>Listening</b>
              <span>{mmss(secs)} · say anything you need to do or remember</span>
            </>
          )}
          {phase === 'hearing' && <b>Listening back…</b>}
          {phase === 'saving' && <b>Sorting it out…</b>}
          {phase === 'done' && <b>{acts.length ? (undone ? 'Undone' : 'Saved') : 'Nothing saved'}</b>}
          {phase === 'error' && <b>Something went wrong</b>}
          {phase === 'error' && <span>{err}</span>}
        </div>

        {heard && phase !== 'listening' && <p class="heard">“{heard.trim()}”</p>}

        {(acts.length > 0 || (phase === 'done' && reply)) && (
          <div class={'ramble-acts' + (undone ? ' undone' : '')}>
            {acts.map((a, i) => (
              <div key={i} style={{ animationDelay: `${i * 60}ms` }}>
                {a}
              </div>
            ))}
            {phase === 'done' && reply && <div class="reply">{reply.trim()}</div>}
          </div>
        )}
      </div>

      <div class="ramble-bottom">
        {phase === 'listening' && holding && <p class="hold-hint">Let go to send · slide away to cancel</p>}
        {phase === 'listening' && !holding && (
          <>
            <button class="pill" onClick={close}>
              Cancel
            </button>
            <button class="pill solid" onClick={finish}>
              Done
            </button>
          </>
        )}
        {(phase === 'hearing' || phase === 'saving') && (
          <button class="pill" onClick={close}>
            Cancel
          </button>
        )}
        {phase === 'done' && (
          <>
            {acts.length > 0 && (
              <button
                class="pill"
                onClick={() => {
                  if (undone) return;
                  revert(undo.current);
                  setUndone(true);
                }}
                disabled={undone}
              >
                Undo
              </button>
            )}
            <button class="pill" onClick={() => (setHolding(false), (released.current = false), start())}>
              Again
            </button>
            <button class="pill solid" onClick={leave}>
              Done
            </button>
          </>
        )}
        {phase === 'error' && (
          <>
            <button class="pill" onClick={close}>
              Close
            </button>
            <button class="pill solid" onClick={() => (setHolding(false), (released.current = false), start())}>
              Try again
            </button>
          </>
        )}
      </div>
    </div>
  );
}
