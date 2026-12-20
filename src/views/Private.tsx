import { useEffect, useState } from 'preact/hooks';
import { privateCount, privateNotes, put, subscribe, uid } from '../store';
import { changeVaultPassword, createVault, lockVault, unlockVault, vaultSetUp, vaultUnlocked } from '../vault';
import { go } from '../router';
import { Icon } from '../icons';
import { NoteRow } from './NoteRow';

/**
 * Private notes: set a password once, unlock to see them. While locked they're hidden everywhere and
 * stored encrypted, on this device and in sync.
 */
export function Private() {
  const [, tick] = useState(0);
  useEffect(() => subscribe(() => tick((n) => n + 1)), []);
  const [pw, setPw] = useState('');
  const [pw2, setPw2] = useState('');
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
  const [changing, setChanging] = useState(false);

  const field = (v: string, set: (s: string) => void, label: string, auto = false) => (
    <label class="field">
      <span>{label}</span>
      <input type="password" value={v} autocomplete="off" autofocus={auto} onInput={(e) => set((e.target as HTMLInputElement).value)} />
    </label>
  );

  // First time, or a new password: choose it (twice), with a plain warning that it can't be recovered.
  if (!vaultSetUp() || changing)
    return (
      <form
        class="page private"
        onSubmit={async (e) => {
          e.preventDefault();
          if (pw.length < 6) return setMsg('Use at least 6 characters');
          if (pw !== pw2) return setMsg("The two passwords don't match");
          setBusy(true);
          setMsg(changing ? 'Encrypting your private notes again…' : 'Setting up…');
          await (changing ? changeVaultPassword(pw) : createVault(pw));
          setBusy(false);
          setChanging(false);
          setPw('');
          setPw2('');
          setMsg('');
        }}
      >
        <h1 class="title">{changing ? 'New password' : 'Private notes'}</h1>
        <p class="lead">
          Private notes are encrypted with a password only you know, on every device and in sync. While they're locked, they're hidden everywhere: Home, the calendar, search, reminders, the widget, the wallpaper and
          the assistant.
        </p>
        <p class="warn">
          <b>Nobody can reset this password.</b> If you forget it, your private notes can't be opened, not even by you. Write it down somewhere safe.
        </p>
        {field(pw, setPw, changing ? 'New password' : 'Choose a password', true)}
        {field(pw2, setPw2, 'Type it again')}
        {msg && <p class="faint">{msg}</p>}
        <div class="row">
          {changing && (
            <button type="button" class="ghost faint" onClick={() => setChanging(false)}>
              Cancel
            </button>
          )}
          <div class="grow" />
          <button class="pill solid" disabled={busy}>
            {changing ? 'Change password' : 'Set up'}
          </button>
        </div>
      </form>
    );

  if (!vaultUnlocked())
    return (
      <form
        class="page private"
        onSubmit={async (e) => {
          e.preventDefault();
          setBusy(true);
          setMsg('Unlocking…');
          const ok = await unlockVault(pw);
          setBusy(false);
          setPw('');
          setMsg(ok ? '' : 'Wrong password');
        }}
      >
        <h1 class="title">
          <Icon n="lock" /> Private notes
        </h1>
        <p class="lead">{privateCount() ? `${privateCount()} private note${privateCount() === 1 ? '' : 's'}, encrypted.` : 'No private notes yet.'} Enter your password to open them.</p>
        {field(pw, setPw, 'Password', true)}
        {msg && (
          <p class="faint" aria-live="polite">
            {msg}
          </p>
        )}
        <div class="row">
          <div class="grow" />
          <button class="pill solid" disabled={busy || !pw}>
            Unlock
          </button>
        </div>
      </form>
    );

  const list = privateNotes();
  return (
    <div class="page private">
      <header class="row">
        <h1 class="title grow">
          <Icon n="unlock" /> Private notes
        </h1>
        <button
          class="pill"
          onClick={() => {
            const now = Date.now();
            const n = put({ id: uid(), title: '', type: 'note', body: '', items: [], created: now, updated: now, vault: true });
            go('note/' + n.id);
          }}
        >
          New
        </button>
        <button class="pill solid" onClick={() => (lockVault(), go('notes'))}>
          Lock
        </button>
      </header>
      {list.map((n) => (
        <NoteRow key={n.id} n={n} />
      ))}
      {!list.length && <p class="empty">No private notes yet. Tap New, or open any note and tap its lock.</p>}
      <p class="faint small">Locks by itself after 2 minutes away. <button class="link" onClick={() => setChanging(true)}>Change password</button></p>
    </div>
  );
}
