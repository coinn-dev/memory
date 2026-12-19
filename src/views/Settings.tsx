import { setPin } from '../lock';
import { useState } from 'preact/hooks';
import { setSettings, useSettings, type Settings } from '../settings';
import { listModels } from '../gemini';
import { backups, googleSignIn, googleSignOut, restore, syncNow, syncOn } from '../sync';
import { merge, raw } from '../store';
import { requestNotify } from '../reminders';
import { applyNow, checkUpdate, version, type Update } from '../ota';
import { android, native } from '../native';
import { notesAsMarkdownZip, notesAsText, shareFile, shareText } from '../export';
import { ago } from '../time';
import { CalendarSettings } from './CalendarSettings';
import { applyPair, pairCode, TOKEN_URL } from '../pair';

const Field = ({ label, k, type = 'text', placeholder }: { label: string; k: keyof Settings; type?: 'text' | 'password'; placeholder?: string }) => {
  const s = useSettings();
  return (
    <label class="field">
      <span>{label}</span>
      <input
        {...({ type } as { type: 'text' })}
        value={String(s[k] ?? '')}
        placeholder={placeholder}
        autocomplete="off"
        spellcheck={false}
        onChange={(e) => setSettings({ [k]: (e.target as HTMLInputElement).value.trim() })}
      />
    </label>
  );
};

export function SettingsView() {
  const s = useSettings();
  const [models, setModels] = useState<string[]>([]);
  const [msg, setMsg] = useState<Record<string, string>>({});
  const [upd, setUpd] = useState<Update | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [pairIn, setPairIn] = useState('');
  const [signing, setSigning] = useState(false);
  const [bk, setBk] = useState<{ id: string; day: string }[] | null>(null);
  const [checking, setChecking] = useState(false);
  const note = (k: string, v: string) => setMsg((m) => ({ ...m, [k]: v }));

  const exportData = async () => {
    const json = JSON.stringify({ v: 1, notes: raw() });
    if (native) {
      if (await shareFile(new TextEncoder().encode(json), `memory-${new Date().toISOString().slice(0, 10)}.json`, 'application/json')) return;
      await navigator.clipboard.writeText(json);
      note('data', 'Backup copied to clipboard.');
    } else {
      const a = document.createElement('a');
      a.href = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
      a.download = `memory-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
    }
  };

  /** One Markdown file per note, in a zip. */
  const exportMd = async () => {
    const z = notesAsMarkdownZip();
    const name = `memory-notes-${new Date().toISOString().slice(0, 10)}.zip`;
    if (native && (await shareFile(z, name, 'application/zip'))) return;
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([z as BlobPart], { type: 'application/zip' }));
    a.download = name;
    a.click();
  };

  /** Every note as plain text (Markdown), readable anywhere, forever. */
  const exportText = async () => {
    const text = notesAsText();
    const name = `memory-notes-${new Date().toISOString().slice(0, 10)}.md`;
    if (native) {
      if (await shareText(text, name)) return;
      await navigator.clipboard.writeText(text);
      note('data', 'All notes copied as text.');
    } else {
      const a = document.createElement('a');
      a.href = URL.createObjectURL(new Blob([text], { type: 'text/markdown' }));
      a.download = name;
      a.click();
    }
  };

  const importData = async (f?: File) => {
    if (!f) return;
    try {
      const n = merge(JSON.parse(await f.text()).notes ?? [], false);
      note('data', `Imported ${n} note${n === 1 ? '' : 's'}.`);
    } catch {
      note('data', 'That file is not a Memory backup.');
    }
  };

  return (
    <div class="page settings">
      <section>
        <h2>Sync</h2>
        {s.google ? (
          <div class="row">
            <span class="grow">Signed in with Google{s.googleEmail && <span class="faint"> · {s.googleEmail}</span>}</span>
            <button
              class="ghost"
              onClick={async () => {
                if (!confirm('Sign out? Your notes stay on this device; they just stop syncing here.')) return;
                await googleSignOut();
                setBk(null);
              }}
            >
              Sign out
            </button>
          </div>
        ) : (
          <>
            <p class="faint">
              Your notes on every device. They're kept in a hidden Memory folder in your own Google Drive that only Memory can open, with a
              snapshot saved every day.
            </p>
            <div class="row">
              <button
                class="google"
                disabled={!android || signing}
                onClick={async () => {
                  setSigning(true);
                  try {
                    await googleSignIn();
                    note('g', '');
                  } catch (e: any) {
                    note('g', /cancel/i.test(String(e?.message)) ? '' : "Couldn't sign in: " + (e?.message ?? e));
                  }
                  setSigning(false);
                }}
              >
                {signing ? 'Signing in…' : 'Sign in with Google'}
              </button>
            </div>
            {!android && <p class="faint">Google sign-in works in the Android app and on the PC. On an iPhone, use the GitHub sync under Advanced.</p>}
            {msg.g && <p class="late">{msg.g}</p>}
          </>
        )}
        {syncOn() && (
          <div class="row">
            <button
              class="ghost"
              disabled={syncing}
              onClick={async () => {
                setSyncing(true);
                await syncNow();
                setSyncing(false);
              }}
            >
              {syncing ? 'Syncing…' : 'Sync now'}
            </button>
            <span class={s.syncError ? 'late' : 'faint'}>{s.syncError || (s.lastSync ? `Synced ${ago(s.lastSync)}` : '')}</span>
          </div>
        )}
        {s.google && (
          <details
            class="adv"
            onToggle={async (e) => {
              if (!(e.target as HTMLDetailsElement).open || bk) return;
              try {
                setBk(await backups());
              } catch (err: any) {
                note('bk', err.message);
              }
            }}
          >
            <summary>Daily snapshots</summary>
            <p class="faint">One a day, the last 30 days. Restoring brings back anything deleted or missing since; nothing you've changed is overwritten.</p>
            {bk === null && !msg.bk && <p class="faint">Loading…</p>}
            {bk?.length === 0 && <p class="faint">The first one is made on the next sync.</p>}
            {bk?.map((b) => (
              <div class="row" key={b.id}>
                <span class="grow">{new Date(b.day + 'T12:00').toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' })}</span>
                <button
                  class="ghost"
                  onClick={async () => {
                    try {
                      const n = await restore(b.id);
                      note('bk', n ? `Brought back ${n} note${n === 1 ? '' : 's'}.` : 'Nothing was missing: all of that day is still here.');
                    } catch (err: any) {
                      note('bk', err.message);
                    }
                  }}
                >
                  Restore
                </button>
              </div>
            ))}
            {msg.bk && <p class="faint">{msg.bk}</p>}
          </details>
        )}
        <details class="adv" open={!!s.ghToken && !s.google}>
          <summary>Advanced: sync through a GitHub Gist</summary>
          <p class="help">
            The older way, for people who already use it. <a href={TOKEN_URL} target="_blank" rel="noreferrer">Create a GitHub token</a> (the gist
            permission is already ticked) and paste it below, or paste a pairing code from a device that already syncs this way.
          </p>
          <Field label="GitHub token" k="ghToken" type="password" placeholder="ghp_…" />
          <form
            class="row pair-row"
            onSubmit={(e) => {
              e.preventDefault();
              const err = applyPair(pairIn);
              note('pair', err || 'Paired. Syncing now…');
              if (!err) setPairIn('');
            }}
          >
            <input class="grow" value={pairIn} onInput={(e) => setPairIn((e.target as HTMLInputElement).value)} placeholder="Paste a pairing code (MEM1-…)" autocomplete="off" spellcheck={false} />
            <button class="ghost" disabled={!pairIn.trim()}>
              Pair
            </button>
          </form>
          {s.ghToken && (
            <div class="row">
              <button
                class="ghost"
                onClick={async () => {
                  const code = pairCode();
                  try {
                    await navigator.clipboard.writeText(code);
                    note('pair', 'Pairing code copied. Paste it on your other device. It unlocks your notes: keep it to yourself.');
                  } catch {
                    prompt('Copy this pairing code to your other device:', code);
                  }
                }}
              >
                Copy pairing code
              </button>
            </div>
          )}
          {msg.pair && <p class="faint">{msg.pair}</p>}
        </details>
      </section>

      <CalendarSettings />

      <details class="adv more">
        <summary>More settings</summary>
        <section>
          <h2>Appearance</h2>
          <div class="seg">
            {(['system', 'light', 'dark'] as const).map((t) => (
              <button key={t} class={s.theme === t ? 'on' : ''} onClick={() => setSettings({ theme: t })}>
                {t[0].toUpperCase() + t.slice(1)}
              </button>
            ))}
          </div>
          <div class="row" style="margin-top:14px">
            <span class="faint">Text size</span>
            <div class="seg" role="radiogroup" aria-label="Text size">
              {([1, 1.15, 1.3] as const).map((z, i) => (
                <button key={z} role="radio" aria-checked={s.textSize === z} class={s.textSize === z ? 'on' : ''} onClick={() => setSettings({ textSize: z })}>
                  {['Normal', 'Large', 'Larger'][i]}
                </button>
              ))}
            </div>
          </div>
          <label class="row check" style="margin-top:10px">
            <input type="checkbox" checked={s.contrast} onChange={(e) => setSettings({ contrast: (e.target as HTMLInputElement).checked })} />
            <span>High contrast</span>
          </label>
        </section>

        <section>
          <h2>AI · Gemini</h2>
          <Field label="API key" k="geminiKey" type="password" placeholder="From aistudio.google.com/apikey" />
          <label class="field">
            <span>Model</span>
            <input list="models" value={s.model} onChange={(e) => setSettings({ model: (e.target as HTMLInputElement).value.trim() || 'gemini-flash-latest' })} />
            <datalist id="models">
              {models.map((m) => (
                <option key={m} value={m} />
              ))}
            </datalist>
          </label>
          <div class="row">
            <button
              class="ghost"
              disabled={!s.geminiKey}
              onClick={async () => {
                try {
                  const m = await listModels(s.geminiKey);
                  setModels(m);
                  note('ai', `Key works · ${m.length} models available`);
                } catch (e: any) {
                  note('ai', e.message);
                }
              }}
            >
              Test key &amp; load models
            </button>
            <span class="faint">{msg.ai}</span>
          </div>
        </section>

        <section>
          <h2>App lock</h2>
          <p class="faint">A PIN when Memory opens, and after 2 minutes away.</p>
          <div class="row">
            {s.lockHash ? (
              <button class="ghost" onClick={() => confirm('Turn off the PIN?') && setPin('')}>
                Turn off PIN
              </button>
            ) : (
              <button
                class="ghost"
                onClick={async () => {
                  const p = prompt('Choose a PIN (4 to 8 digits)') ?? '';
                  if (!/^\d{4,8}$/.test(p)) return p && alert('Use 4 to 8 digits.');
                  if (prompt('Enter it once more') !== p) return alert("The PINs didn't match.");
                  await setPin(p);
                  note('lock', 'PIN on. Forget it and you can still get in by reinstalling and signing in to sync.');
                }}
              >
                Set a PIN
              </button>
            )}
            <span class="faint">{msg.lock}</span>
          </div>
        </section>

        <section>
          <h2>Reminders</h2>
          <div class="row">
            <button class="ghost" onClick={async () => note('rem', (await requestNotify()) ? 'Notifications on.' : 'Notifications blocked.')}>
              Enable notifications
            </button>
            <span class="faint">{msg.rem}</span>
          </div>
        </section>

        <section>
          <h2>Updates</h2>
          <p class="faint">
            Memory {version}. Updates install by themselves.
          </p>
          {native && <Field label="Update manifest URL" k="updateUrl" placeholder="https://…/update.json" />}
          <div class="row">
            <button class="ghost" disabled={checking} onClick={async () => (setChecking(true), setUpd(await checkUpdate()), setChecking(false))}>
              {checking ? 'Checking…' : 'Check for updates'}
            </button>
            {upd?.state === 'ready' && (
              <button class="ghost" onClick={() => applyNow(upd.id)}>
                Restart to update to {upd.version}
              </button>
            )}
            {upd?.state === 'apk' && (
              <button class="ghost" onClick={() => (location.href = upd.apk)}>
                Download app {upd.version}
              </button>
            )}
            <span class="faint">
              {upd?.state === 'none' && 'Up to date.'}
              {upd?.state === 'web' && 'Web version updates automatically.'}
              {upd?.state === 'error' && upd.msg}
            </span>
          </div>
        </section>

        <section>
          <h2>Data</h2>
          <div class="row">
            <button class="ghost" onClick={exportData}>
              Export backup
            </button>
            <button class="ghost" onClick={exportText}>
              Export as text
            </button>
            <button class="ghost" onClick={exportMd}>
              Markdown files
            </button>
            <label class="ghost btn">
              Import
              <input type="file" accept="application/json,.json" hidden onChange={(e) => importData((e.target as HTMLInputElement).files?.[0])} />
            </label>
            <span class="faint">{msg.data}</span>
          </div>
          <p class="faint">Everything is stored on this device and works offline. "Export as text" gives you every note as plain text you can keep anywhere, so your notes outlive the app.</p>
        </section>
      </details>
    </div>
  );
}
