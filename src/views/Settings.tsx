import { setPin } from '../lock';
import { useEffect, useState } from 'preact/hooks';
import { ACCENTS, setSettings, useSettings, type Settings } from '../settings';
import { vaultSetUp } from '../vault';
import { go } from '../router';
import { privateCount } from '../store';
import { listModels } from '../gemini';
import { backups, googleSignIn, googleSignOut, restore, syncNow, syncOn } from '../sync';
import { merge, raw } from '../store';
import { requestNotify } from '../reminders';
import { applyNow, checkUpdate, installApk, version, type Update } from '../ota';
import { chromeExt, googleAuth, native } from '../native';
import { notesAsMarkdownZip, notesAsText, shareFile, shareText } from '../export';
import { ago } from '../time';
import { CalendarSettings } from './CalendarSettings';
import { Group, More, Row } from './Group';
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
  const [updMsg, setUpdMsg] = useState('');
  const note = (k: string, v: string) => setMsg((m) => ({ ...m, [k]: v }));

  const exportData = async () => {
    const json = JSON.stringify({ v: 1, notes: raw() });
    if (native) {
      if (await shareFile(new TextEncoder().encode(json), `memory-${new Date().toISOString().slice(0, 10)}.json`, 'application/json')) return;
      await navigator.clipboard.writeText(json);
      note('data', 'Backup copied to the clipboard');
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
      note('data', 'All notes copied as text');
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

  const theme = (['system', 'light', 'dark'] as const).map((t) => (
    <button key={t} role="radio" aria-checked={s.theme === t} class={s.theme === t ? 'on' : ''} onClick={() => setSettings({ theme: t })}>
      {t[0].toUpperCase() + t.slice(1)}
    </button>
  ));

  return (
    <div class="page settings">
      <h1 class="page-h">Settings</h1>

      <Group
        title="Sync"
        foot={
          !s.google &&
          "Your notes, calendars and preferences on every device. They're kept in a hidden Memory folder in your own Google Drive that only Memory can open"
        }
      >
        {s.google ? (
          <Row label="Google" sub={s.googleEmail || 'Signed in'}>
            <button
              class="tbtn"
              onClick={async () => {
                if (!confirm('Sign out? Your notes stay on this device; they just stop syncing here.')) return;
                await googleSignOut();
                setBk(null);
              }}
            >
              Sign out
            </button>
          </Row>
        ) : (
          <Row
            label="Google"
            sub={msg.g || (!googleAuth ? 'Works in the Android app, on a Chromebook and on the PC' : 'Not signed in')}
            bad={!!msg.g}
          >
            <button
              class="pbtn"
              disabled={!googleAuth || signing}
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
              {signing ? 'Signing in…' : 'Sign in'}
            </button>
          </Row>
        )}
        {syncOn() && (
          <Row
            label={
              <span class="sync-state">
                <span class={'sdot' + (s.syncError ? ' off' : '')} aria-hidden="true" />
                {s.syncError ? 'Not synced' : 'Synced'}
              </span>
            }
            sub={s.syncError || (s.lastSync ? ago(s.lastSync) : 'Waiting for the first sync')}
            bad={!!s.syncError}
          >
            <button
              class="tbtn"
              disabled={syncing}
              onClick={async () => {
                setSyncing(true);
                await syncNow();
                setSyncing(false);
              }}
            >
              {syncing ? 'Syncing…' : 'Sync now'}
            </button>
          </Row>
        )}
        {s.google && (
          <More
            label="Daily snapshots"
            sub="One a day, the last 30 days"
            onToggle={async (e) => {
              if (!(e.target as HTMLDetailsElement).open || bk) return;
              try {
                setBk(await backups());
              } catch (err: any) {
                note('bk', err.message);
              }
            }}
          >
            {bk === null && !msg.bk && <Row label={<span class="faint">Loading…</span>} />}
            {bk?.length === 0 && <Row label={<span class="faint">The first one is made on the next sync</span>} />}
            {bk?.map((b) => (
              <Row key={b.id} label={new Date(b.day + 'T12:00').toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' })}>
                <button
                  class="tbtn"
                  onClick={async () => {
                    try {
                      const n = await restore(b.id);
                      note('bk', n ? `Brought back ${n} note${n === 1 ? '' : 's'}` : 'Nothing was missing: all of that day is still here');
                    } catch (err: any) {
                      note('bk', err.message);
                    }
                  }}
                >
                  Restore
                </button>
              </Row>
            ))}
            <p class="srow-note">{msg.bk || "Restoring brings back anything deleted or missing since. Nothing you've changed is overwritten."}</p>
          </More>
        )}
        <More label="GitHub Gist" sub="The older way to sync" open={!!s.ghToken && !s.google}>
          <div class="srow-pad">
            <Field label="GitHub token" k="ghToken" type="password" placeholder="ghp_…" />
            <form
              class="pair-row"
              onSubmit={(e) => {
                e.preventDefault();
                const err = applyPair(pairIn);
                note('pair', err || 'Paired. Syncing now…');
                if (!err) setPairIn('');
              }}
            >
              <label class="field grow">
                <span>Pairing code</span>
                <input value={pairIn} onInput={(e) => setPairIn((e.target as HTMLInputElement).value)} placeholder="MEM1-…" autocomplete="off" spellcheck={false} />
              </label>
              <button class="tbtn" disabled={!pairIn.trim()}>
                Pair
              </button>
            </form>
            {s.ghToken && (
              <button
                class="tbtn"
                onClick={async () => {
                  const code = pairCode();
                  try {
                    await navigator.clipboard.writeText(code);
                    note('pair', 'Pairing code copied. Paste it on your other device. It unlocks your notes: keep it to yourself');
                  } catch {
                    prompt('Copy this pairing code to your other device:', code);
                  }
                }}
              >
                Copy pairing code
              </button>
            )}
            <p class="srow-note">
              {msg.pair || (
                <>
                  <a href={TOKEN_URL} target="_blank" rel="noreferrer">
                    Create a GitHub token
                  </a>{' '}
                  (the gist permission is already ticked) and paste it above, or paste a pairing code from a device that already syncs this way.
                </>
              )}
            </p>
          </div>
        </More>
      </Group>

      <CalendarSettings />

      <Group title="Appearance">
        <Row label="Theme">
          <div class="seg" role="radiogroup" aria-label="Theme">
            {theme}
          </div>
        </Row>
        <Row label="Text size">
          <div class="seg" role="radiogroup" aria-label="Text size">
            {([1, 1.15, 1.3] as const).map((z, i) => (
              <button key={z} role="radio" aria-checked={s.textSize === z} class={s.textSize === z ? 'on' : ''} onClick={() => setSettings({ textSize: z })}>
                {['Normal', 'Large', 'Larger'][i]}
              </button>
            ))}
          </div>
        </Row>
        <Row stack label="Button colour" sub={(ACCENTS.find(([, c]) => c === s.accent)?.[0] ?? 'Your own colour') + ' · main buttons, switches and today in the calendar'}>
          <div class="accents" role="radiogroup" aria-label="Button colour">
            {ACCENTS.map(([name, c]) => (
              <button
                key={name}
                role="radio"
                aria-checked={s.accent === c}
                aria-label={name}
                title={name}
                class={'accent-dot' + (s.accent === c ? ' on' : '') + (c ? '' : ' ink')}
                style={c ? { background: c } : undefined}
                onClick={() => setSettings({ accent: c })}
              />
            ))}
            <label class={'accent-dot custom' + (s.accent && !ACCENTS.some(([, c]) => c === s.accent) ? ' on' : '')} title="Pick any colour" style={s.accent && !ACCENTS.some(([, c]) => c === s.accent) ? { background: s.accent } : undefined}>
              <input type="color" aria-label="Pick any colour" value={s.accent || '#c0342a'} onChange={(e) => setSettings({ accent: (e.target as HTMLInputElement).value.toLowerCase() })} />
            </label>
          </div>
        </Row>
        <label class="srow tap">
          <div class="srow-l">
            <div class="srow-t">High contrast</div>
            <div class="srow-s">Darker text and lines</div>
          </div>
          <input class="switch" type="checkbox" role="switch" checked={s.contrast} onChange={(e) => setSettings({ contrast: (e.target as HTMLInputElement).checked })} />
        </label>
      </Group>

      <Group title="Assistant" foot={msg.ai || 'Uses your own Gemini key. It reads your notes and calendar to answer'}>
        <div class="srow-pad">
          <Field label="Gemini API key" k="geminiKey" type="password" placeholder="From aistudio.google.com/apikey" />
          <label class="field">
            <span>Model</span>
            <input list="models" value={s.model} onChange={(e) => setSettings({ model: (e.target as HTMLInputElement).value.trim() || 'gemini-flash-latest' })} />
            <datalist id="models">
              {models.map((m) => (
                <option key={m} value={m} />
              ))}
            </datalist>
          </label>
        </div>
        <Row label="Check the key" sub="And load the models it can use">
          <button
            class="tbtn"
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
            Test
          </button>
        </Row>
      </Group>

      <Group title="Private notes" foot="Encrypted with a password only you know. Nobody can reset it, so keep it somewhere safe">
        <Row label="Private notes" sub={vaultSetUp() ? (privateCount() ? `${privateCount()} private` : 'None yet') : 'Hidden and encrypted notes, behind a password'}>
          <button class="tbtn" onClick={() => go('private')}>
            {vaultSetUp() ? 'Open' : 'Set up'}
          </button>
        </Row>
        {vaultSetUp() && (
          <label class="srow tap">
            <div class="srow-l">
              <div class="srow-t">Hide from Notes</div>
              <div class="srow-s">No Private notes row in Notes. Open them from here instead</div>
            </div>
            <input class="switch" type="checkbox" role="switch" checked={s.privateHidden} onChange={(e) => setSettings({ privateHidden: (e.target as HTMLInputElement).checked })} />
          </label>
        )}
      </Group>

      {chromeExt && <ChromebookGroup />}

      <Group title="Privacy">
        <Row label="Reminders" sub={msg.rem || 'With Done, In 1 hour and Directions right on them'}>
          <button class="tbtn" onClick={async () => note('rem', (await requestNotify()) ? 'Notifications are on' : 'Notifications are blocked in your phone settings')}>
            Turn on
          </button>
        </Row>
        <Row label="Heads-up" sub="Before anything with a time. Trips use their own travel time">
          <div class="seg" role="radiogroup" aria-label="Heads-up">
            {([0, 10, 30] as const).map((m) => (
              <button key={m} role="radio" aria-checked={(s.notifyAhead ?? 10) === m} class={(s.notifyAhead ?? 10) === m ? 'on' : ''} onClick={() => setSettings({ notifyAhead: m })}>
                {m ? `${m} min` : 'Off'}
              </button>
            ))}
          </div>
        </Row>
        <label class="srow tap">
          <div class="srow-l">
            <div class="srow-t">Morning summary</div>
            <div class="srow-s">What's on today, at 8:00</div>
          </div>
          <input class="switch" type="checkbox" role="switch" checked={s.morningBrief !== false} onChange={(e) => setSettings({ morningBrief: (e.target as HTMLInputElement).checked })} />
        </label>
        <label class="srow tap">
          <div class="srow-l">
            <div class="srow-t">Calendar events</div>
            <div class="srow-s">A heads-up before events from your calendars</div>
          </div>
          <input class="switch" type="checkbox" role="switch" checked={s.notifyEvents !== false} onChange={(e) => setSettings({ notifyEvents: (e.target as HTMLInputElement).checked })} />
        </label>
        <Row label="App lock" sub={msg.lock || (s.lockHash ? 'PIN on · asks after 2 minutes away' : 'A PIN when Memory opens')}>
          {s.lockHash ? (
            <button class="tbtn" onClick={() => confirm('Turn off the PIN?') && setPin('')}>
              Turn off
            </button>
          ) : (
            <button
              class="tbtn"
              onClick={async () => {
                const p = prompt('Choose a PIN (4 to 8 digits)') ?? '';
                if (!/^\d{4,8}$/.test(p)) return p && alert('Use 4 to 8 digits.');
                if (prompt('Enter it once more') !== p) return alert("The PINs didn't match.");
                await setPin(p);
                note('lock', 'PIN on. Forgot it? Reinstall and sign in to sync to get your notes back');
              }}
            >
              Set PIN
            </button>
          )}
        </Row>
      </Group>

      <Group title="Your data" foot={msg.data || 'Everything lives on this device and works offline. Exports are yours to keep anywhere'}>
        <Row label="Backup" sub="Everything, to restore later">
          <button class="tbtn" onClick={exportData}>
            Export
          </button>
          <label class="tbtn">
            Import
            <input type="file" accept="application/json,.json" hidden onChange={(e) => importData((e.target as HTMLInputElement).files?.[0])} />
          </label>
        </Row>
        <Row label="As text" sub="Every note in one Markdown file">
          <button class="tbtn" onClick={exportText}>
            Export
          </button>
        </Row>
        <Row label="As files" sub="One Markdown file per note, for Obsidian or Notion">
          <button class="tbtn" onClick={exportMd}>
            Export
          </button>
        </Row>
      </Group>

      <Group title="About">
        <Row
          label={`Memory ${version}`}
          sub={
            updMsg ||
            (upd?.state === 'none'
              ? 'Up to date'
              : upd?.state === 'web'
                ? 'The web version updates by itself'
                : upd?.state === 'error'
                  ? upd.msg
                  : upd?.state === 'ready'
                    ? `${upd.version} is ready`
                    : upd?.state === 'apk'
                      ? `${upd.version} needs a quick install`
                      : upd?.state === 'zip'
                        ? `${upd.version} is out: download it and reload Memory on chrome://extensions`
                      : 'Updates install by themselves')
          }
          bad={upd?.state === 'error'}
        >
          {upd?.state === 'ready' ? (
            <button class="tbtn" onClick={() => applyNow(upd.id)}>
              Restart
            </button>
          ) : upd?.state === 'zip' ? (
            <button class="tbtn" onClick={() => window.open(upd.zip, '_blank')}>
              Download
            </button>
          ) : upd?.state === 'apk' ? (
            <button class="tbtn" onClick={async () => setUpdMsg(await installApk(upd.apk))}>
              Install
            </button>
          ) : (
            <button class="tbtn" disabled={checking} onClick={async () => (setChecking(true), setUpd(await checkUpdate()), setChecking(false))}>
              {checking ? 'Checking…' : 'Check'}
            </button>
          )}
        </Row>
      </Group>
    </div>
  );
}

/** Chromebook (the Chrome extension): open at sign-in, and the shortcut to open it from anywhere. */
function ChromebookGroup() {
  const [start, setStart] = useState(true);
  useEffect(() => void import('../chrome').then(({ extGet }) => extGet('openAtStart', true).then(setStart)), []);
  return (
    <Group title="Chromebook" foot="Ctrl+Shift+M opens Memory from anywhere. Press the full-screen key, or put Memory on a desk of its own">
      <Row label="Desk view" sub="Today, the month and what's coming up, full screen and always current. Keep it on a desk of its own">
        <button
          class="tbtn"
          onClick={() => {
            const c = (globalThis as any).chrome;
            c.windows.create({ url: c.runtime.getURL('index.html#/desk'), type: 'popup', state: 'fullscreen', focused: true });
          }}
        >
          Open
        </button>
      </Row>
      <label class="srow tap">
        <div class="srow-l">
          <div class="srow-t">Open when you sign in</div>
          <div class="srow-s">Memory's window is ready when you start the Chromebook</div>
        </div>
        <input
          class="switch"
          type="checkbox"
          role="switch"
          checked={start}
          onChange={async (e) => {
            const on = (e.target as HTMLInputElement).checked;
            setStart(on);
            await (await import('../chrome')).extSet({ openAtStart: on });
          }}
        />
      </label>
    </Group>
  );
}
