import { useEffect, useState } from 'preact/hooks';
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
      {loaded && r0 !== 'ramble' && (
        // Ramble from anywhere: one tap and it's already listening
        <button class={'ramble-fab' + (r0 === 'ai' ? ' raised' : '')} onClick={() => (navigator.vibrate?.(10), go('ramble'))} aria-label="Ramble: say what's on your mind (Alt+R)" title="Ramble · Alt+R">
          <Icon n="mic" s={r0 === "ai" ? 20 : 26} />
        </button>
      )}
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
