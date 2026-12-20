import { useEffect, useState } from 'preact/hooks';
import { watchExt } from '../chrome';
import { addSource, cacheOf, calPrefs, hlOf, HLS, liveSources, putSource, refresh, removeSource, setCalPrefs, useCalendar, type CalSource, type SourceKind } from '../cal';
import { Icon } from '../icons';
import { ago } from '../time';
import { Group, More, Row } from './Group';
import { CAL_STYLES, setSettings, useSettings } from '../settings';
import { android, chromeExt, googleAuth } from '../native';

const KIND: Record<SourceKind, string> = { ics: 'Calendar link', notion: 'Notion', file: 'Uploaded file', google: 'Google account' };

function status(s: CalSource): [string, boolean] {
  if (s.off) return ['Hidden', false];
  const c = cacheOf(s.id);
  if (!c) return ['Loading…', false];
  if (c.err) return [c.err, true];
  return [`${KIND[s.kind]} · ${c.events.length} event${c.events.length === 1 ? '' : 's'} · ${ago(c.at)}`, false];
}

export function CalendarSettings() {
  useCalendar();
  const st = useSettings();
  const [form, setForm] = useState<'' | 'ics' | 'notion'>('');
  const [f, setF] = useState<Record<string, string>>({});
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
  const [wallMsg, setWallMsg] = useState('');
  const [screens, setScreens] = useState<{ id: string; name: string }[]>([]);
  useEffect(() => void (chromeExt && import('../chrome').then(({ extScreens }) => extScreens().then(setScreens))), [st.wallpaper]);
  useEffect(
    () =>
      chromeExt
        ? (watchExt<any>('wallStatus', (w) =>
            setWallMsg(
              !w ? '' : w.ok ? `On your wallpaper since ${new Date(w.at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}${w.screens > 1 ? ` · ${w.screens} screens` : ''}` : "ChromeOS didn't take the wallpaper: " + w.err,
            ),
          ) as () => void)
        : undefined,
    [],
  );
  const list = liveSources().sort((a, b) => a.name.localeCompare(b.name));
  const set = (k: string) => (e: Event) => setF({ ...f, [k]: (e.target as HTMLInputElement).value });

  const submit = (e: Event) => {
    e.preventDefault();
    if (form === 'ics') {
      const url = (f.url ?? '').trim();
      if (!/^(https?|webcal):\/\//i.test(url)) return setMsg('Paste a link that starts with https:// or webcal://');
      addSource({ kind: 'ics', name: f.name?.trim() || (/google/.test(url) ? 'Google Calendar' : /icloud/.test(url) ? 'iCloud' : 'Calendar'), url });
    } else if (form === 'notion') {
      if (!f.token?.trim() || !f.database?.trim()) return setMsg('Both the secret and the database link are needed.');
      addSource({ kind: 'notion', name: f.name?.trim() || 'Notion', token: f.token.trim(), database: f.database.trim(), dateProp: f.dateProp?.trim() || undefined });
    }
    setForm('');
    setF({});
    setMsg('');
  };

  const upload = async (files: FileList | null) => {
    for (const file of Array.from(files ?? [])) {
      const text = await file.text();
      if (!/BEGIN:VCALENDAR/i.test(text)) {
        setMsg(`${file.name} isn't a calendar file`);
        continue;
      }
      addSource({ kind: 'file', name: file.name.replace(/\.ics$/i, ''), ics: text });
      setMsg(`Added ${file.name}`);
    }
  };

  /** Google Calendar from the account itself: editable by the assistant, no secret link needed. */
  const google = async () => {
    setMsg('Opening Google…');
    try {
      await (await import('../gcal')).connect();
      const have = liveSources().find((s) => s.kind === 'google');
      if (have) {
        putSource({ ...have, off: false });
        refresh(have.id);
      } else addSource({ kind: 'google', name: 'Google Calendar' });
      // The same calendar added earlier by its secret link would show twice: hide that one.
      for (const s of liveSources()) if (s.kind === 'ics' && /calendar\.google\.com/i.test(s.url ?? '') && !s.off) putSource({ ...s, off: true });
      setMsg('Google Calendar is connected. The assistant can add and change events in it now');
    } catch (e: any) {
      setMsg("Couldn't connect Google Calendar: " + (e?.message ?? e));
    }
  };

  const toggle = (k: 'ics' | 'notion') => (setForm(form === k ? '' : k), setF({}), setMsg(''));

  return (
    <Group title="Calendars" foot={msg || 'Shown next to your timed notes, on the PC wallpaper and the widget. Tap a circle to change its highlight. The list syncs to your other devices'}>
      {list.map((s) => {
        const [st, bad] = status(s);
        return (
          <div key={s.id} class={'srow src' + (s.off ? ' off' : '')}>
            <button
              class={'hlswatch hl-' + hlOf(s.id)}
              title="Highlight colour"
              aria-label={`Highlight colour for ${s.name}: ${hlOf(s.id)}. Tap to change`}
              onClick={() => putSource({ ...s, color: HLS[(HLS.indexOf(hlOf(s.id)) + 1) % HLS.length] })}
            />
            <div class="srow-l">
              <div class="srow-t">{s.name || KIND[s.kind]}</div>
              <div class={'srow-s' + (bad ? ' late' : '')}>{st}</div>
            </div>
            <div class="srow-r">
              <button class="tbtn" onClick={() => putSource({ ...s, off: !s.off || undefined })}>
                {s.off ? 'Show' : 'Hide'}
              </button>
              <button class="icon" aria-label={`Remove ${s.name}`} onClick={() => confirm(`Remove “${s.name}”?`) && removeSource(s.id)}>
                <Icon n="trash" s={18} />
              </button>
            </div>
          </div>
        );
      })}

      <Row label="Add a calendar">
        {googleAuth && (
          <button class="tbtn" onClick={google}>
            Google
          </button>
        )}
        <button class={'tbtn' + (form === 'ics' ? ' on' : '')} onClick={() => toggle('ics')}>
          Link
        </button>
        <button class={'tbtn' + (form === 'notion' ? ' on' : '')} onClick={() => toggle('notion')}>
          Notion
        </button>
        <label class="tbtn">
          File
          <input type="file" accept=".ics,text/calendar" multiple hidden onChange={(e) => upload((e.target as HTMLInputElement).files)} />
        </label>
      </Row>

      {form && (
        <form class="srow-pad src-form" key={form} onSubmit={submit}>
          <label class="field">
            <span>Name</span>
            <input value={f.name ?? ''} onInput={set('name')} placeholder={form === 'notion' ? 'Notion' : 'Personal'} autocomplete="off" />
          </label>
          {form === 'ics' ? (
            <>
              <label class="field">
                <span>Link</span>
                <input value={f.url ?? ''} onInput={set('url')} placeholder="https://… or webcal://…" autocomplete="off" spellcheck={false} />
              </label>
              <ul class="how">
                <li>
                  <b>Google</b> calendar.google.com → Settings → pick the calendar → Integrate calendar → Secret address in iCal format
                </li>
                <li>
                  <b>iCloud</b> share the calendar as a Public Calendar and copy its webcal link
                </li>
                <li>
                  <b>Outlook</b> Settings → Calendar → Shared calendars → Publish → ICS link
                </li>
              </ul>
            </>
          ) : (
            <>
              <label class="field">
                <span>Integration secret</span>
                <input type="password" value={f.token ?? ''} onInput={set('token')} placeholder="ntn_…" autocomplete="off" spellcheck={false} />
              </label>
              <label class="field">
                <span>Database link</span>
                <input value={f.database ?? ''} onInput={set('database')} placeholder="https://www.notion.so/…" autocomplete="off" spellcheck={false} />
              </label>
              <label class="field">
                <span>Date property (optional)</span>
                <input value={f.dateProp ?? ''} onInput={set('dateProp')} placeholder="Found automatically" autocomplete="off" />
              </label>
              <p class="srow-note">
                Make an internal integration at notion.so/profile/integrations and copy its secret. Then open your database → ••• → Connections → add the
                integration, and paste the database's link here.
              </p>
            </>
          )}
          <div class="form-actions">
            <button type="button" class="tbtn" onClick={() => setForm('')}>
              Cancel
            </button>
            <button class="pbtn">Add</button>
          </div>
        </form>
      )}

      {list.length > 0 && (
        <Row label="Refresh" sub="Calendars refresh by themselves every few minutes">
          <button class="tbtn" disabled={busy} onClick={async () => (setBusy(true), await refresh(), setBusy(false))}>
            {busy ? 'Refreshing…' : 'Refresh now'}
          </button>
        </Row>
      )}

      {(android || chromeExt) && (
        <label class="srow tap">
          <div class="srow-l">
            <div class="srow-t">Wallpaper</div>
            <div class="srow-s">{(st.wallpaper && wallMsg) || "Today, the month and what's coming up on your wallpaper, like on the PC. Best on a Chromebook or tablet"}</div>
          </div>
          <input
            class="switch"
            type="checkbox"
            role="switch"
            checked={!!st.wallpaper}
            onChange={async (e) => {
              const on = (e.target as HTMLInputElement).checked;
              setSettings({ wallpaper: on });
              try {
                await (await import('../widget')).setWallpaper(on);
                setMsg(on ? 'Your wallpaper shows your day now' : 'Wallpaper updates are off. Pick another wallpaper in your device settings');
              } catch (err: any) {
                setMsg("Couldn't set the wallpaper: " + (err?.message ?? err));
              }
            }}
          />
        </label>
      )}

      {chromeExt && st.wallpaper && screens.length > 1 && (
        <Row label="Fit the wallpaper to" sub="ChromeOS shows one wallpaper on every screen. The one you pick gets it uncropped">
          <select
            value={st.wallScreen}
            aria-label="Fit the wallpaper to"
            onChange={async (e) => {
              setSettings({ wallScreen: (e.target as HTMLSelectElement).value });
              await (await import('../widget')).setWallpaper(true);
            }}
          >
            <option value="">All screens</option>
            {screens.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name}
              </option>
            ))}
          </select>
        </Row>
      )}

      <More label="Calendar style" sub={(CAL_STYLES.find(([id]) => id === st.calStyle) ?? CAL_STYLES[0])[1] + ' · on the widget and the PC desk card'}>
        {CAL_STYLES.map(([id, name, what]) => (
          <button key={id} class="srow pick" role="radio" aria-checked={st.calStyle === id} onClick={() => setSettings({ calStyle: id })}>
            <span class={'style-dot sd-' + id} aria-hidden="true" />
            <div class="srow-l">
              <div class="srow-t">{name}</div>
              <div class="srow-s">{what}</div>
            </div>
            {st.calStyle === id && <Icon n="check" s={16} />}
          </button>
        ))}
      </More>

      <Row label="Week starts on">
        <div class="seg" role="radiogroup" aria-label="Week starts on">
          {([1, 0] as const).map((d) => (
            <button key={d} role="radio" aria-checked={calPrefs().weekStart === d} class={calPrefs().weekStart === d ? 'on' : ''} onClick={() => setCalPrefs({ weekStart: d })}>
              {d ? 'Monday' : 'Sunday'}
            </button>
          ))}
        </div>
      </Row>
    </Group>
  );
}
