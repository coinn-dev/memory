import { useEffect, useRef, useState } from 'preact/hooks';
import { go, useRoute } from './router';
import { Icon, type IconName } from './icons';
import { create, ready } from './store';
import { Home } from './views/Home';
import { Notes } from './views/Notes';
import { Editor } from './views/Editor';
import { AI } from './views/AI';
import { SettingsView } from './views/Settings';
import { Calendar } from './views/Calendar';
import { Ramble } from './views/Ramble';
import { UpdateBar } from './views/UpdateBar';
import { Toast } from './views/Toast';
import { KeyAsk, SignInAsk, Tour } from './views/Tour';
import { googleAuth } from './native';
import { Desk } from './views/Desk';
import { Private } from './views/Private';
import { Lock } from './views/Lock';
import { isLocked, onLock } from './lock';
import { useSettings } from './settings';

const NAV: [string, string, IconName][] = [
  ['home', 'Home', 'home'],
  ['calendar', 'Calendar', 'cal'],
  ['notes', 'Notes', 'notes'],
  ['ai', 'AI', 'ai'],
  ['settings', 'Settings', 'settings'],
];

/**
 * Keyboard shortcuts, the same as Memory on the PC (handy on a Chromebook or with a keyboard):
 * Ctrl+N new note, Ctrl+K or Ctrl+F search, Ctrl+1–5 the tabs, Esc closes a note.
 */
function shortcuts(e: KeyboardEvent) {
  const typing = /^(INPUT|TEXTAREA|SELECT)$/.test((e.target as HTMLElement)?.tagName) || (e.target as HTMLElement)?.isContentEditable;
  const mod = e.ctrlKey || e.metaKey;
  if (mod && !e.shiftKey && !e.altKey) {
    const k = e.key.toLowerCase();
    if (k === 'n') return e.preventDefault(), go('note/' + create('note').id);
    if (k === 'k' || k === 'f') {
      e.preventDefault();
      go('notes');
      setTimeout(() => (document.querySelector('.search input') as HTMLInputElement | null)?.focus(), 60);
      return;
    }
    const tab = NAV[Number(e.key) - 1];
    if (tab) return e.preventDefault(), go(tab[0]);
  }
  // Alt+R from anywhere: Ramble
  if (e.altKey && !mod && !e.shiftKey && e.key.toLowerCase() === 'r' && location.hash !== '#/ramble') return e.preventDefault(), go('ramble');
  if (e.key === 'Escape' && !typing && location.hash.startsWith('#/note/') && !document.querySelector('.sheet')) go('notes');
}

/**
 * Ramble from anywhere: hold the red button and talk, let go to send (slide off it to cancel). A quick tap
 * shows how; Enter or Alt+R opens Ramble to talk hands-free.
 */
function RambleButton({ top }: { top: boolean }) {
  const [hold, setHold] = useState<'off' | 'on' | 'away'>('off');
  const [open, setOpen] = useState(false);
  const [hint, setHint] = useState(false);
  const t = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const from = useRef({ x: 0, y: 0 });
  const state = useRef(hold);
  state.current = hold;

  const down = (e: PointerEvent) => {
    if (e.button > 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    from.current = { x: e.clientX, y: e.clientY };
    setHint(false);
    t.current = setTimeout(() => {
      navigator.vibrate?.(18);
      setHold('on');
      setOpen(true);
    }, 140);
  };
  const move = (e: PointerEvent) => {
    if (state.current === 'off') return;
    const far = Math.hypot(e.clientX - from.current.x, e.clientY - from.current.y) > 110;
    if (far !== (state.current === 'away')) (navigator.vibrate?.(8), setHold(far ? 'away' : 'on'));
  };
  const up = () => {
    clearTimeout(t.current);
    if (state.current === 'off') {
      // a tap: show how it works
      setHint(true);
      setTimeout(() => setHint(false), 2600);
      return;
    }
    dispatchEvent(new Event(state.current === 'away' ? 'ramble-cancel' : 'ramble-release'));
    setHold('off');
  };

  return (
    <>
      {open && <Ramble held onClose={() => setOpen(false)} />}
      {(!open || hold !== 'off') && (
        <div class={'ramble-fab-wrap' + (top ? ' top' : '')}>
          {hint && <span class="ramble-tip">Hold to talk</span>}
          <button
            class={'ramble-fab' + (hold === 'on' ? ' live' : hold === 'away' ? ' away' : '')}
            onPointerDown={down}
            onPointerMove={move}
            onPointerUp={up}
            onPointerCancel={up}
            onContextMenu={(e) => e.preventDefault()}
            onClick={(e) => e.detail === 0 && go('ramble')} // keyboard: Enter/Space opens Ramble
            aria-label="Ramble: hold to talk, let go to send. Press Enter or Alt+R to talk hands-free"
          >
            <span class="ramble-fab-ring" aria-hidden="true" />
            <Icon n={hold === 'away' ? 'x' : 'mic'} s={top ? 20 : 26} />
          </button>
        </div>
      )}
    </>
  );
}

export function App() {
  useEffect(() => (addEventListener('keydown', shortcuts), () => removeEventListener('keydown', shortcuts)), []);
  const [r0 = 'home', r1, r2] = useRoute();
  const [loaded, setLoaded] = useState(false);
  useEffect(() => void ready.then(() => setLoaded(true)), []);
  const s = useSettings();
  const [, relock] = useState(0);
  useEffect(() => onLock(() => relock((x) => x + 1)), []);
  if (isLocked()) return <Lock />;
  if (r0 === 'desk') return <Desk />;
  const section = r0 === 'note' || r0 === 'private' ? 'notes' : r0 === 'ramble' ? 'calendar' : r0;

  return (
    <div class="app">
      <nav class="nav">
        {NAV.map(([id, label, icon]) => (
          <a key={id} href={`#/${id}`} class={section === id ? 'on' : ''} aria-label={label}>
            <Icon n={icon} />
            <span>{label}</span>
          </a>
        ))}
      </nav>
      {loaded && r0 !== 'ramble' && <RambleButton top={r0 === 'ai'} />}
      <main class={'main' + (r0 === 'ramble' ? '' : ' view-in')} key={r0 === 'note' ? 'note/' + r1 : r0}>
        {!loaded ? null : r0 === 'note' && r1 ? (
          <Editor key={r1} id={r1} />
        ) : r0 === 'calendar' ? (
          <Calendar key={r1 ?? ''} day={r1} add={r2 === 'add'} />
        ) : r0 === 'ramble' ? (
          <Ramble />
        ) : r0 === 'private' ? (
          <Private />
        ) : r0 === 'notes' ? (
          <Notes />
        ) : r0 === 'ai' ? (
          <AI />
        ) : r0 === 'settings' ? (
          <SettingsView />
        ) : (
          <Home />
        )}
      </main>
      <UpdateBar />
      <Toast />
      {!loaded ? null : googleAuth && !s.google && !s.ghToken && !s.signInAsked ? <SignInAsk /> : !s.geminiKey && !s.keyAsked ? <KeyAsk /> : !s.toured && <Tour />}
    </div>
  );
}
