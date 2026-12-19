import { useState } from 'preact/hooks';
import { addSource, cacheOf, calPrefs, hlOf, HLS, liveSources, putSource, refresh, removeSource, setCalPrefs, useCalendar, type CalSource, type SourceKind } from '../cal';
import { Icon } from '../icons';
import { ago } from '../time';

const KIND: Record<SourceKind, string> = { ics: 'Calendar link', notion: 'Notion', file: 'Uploaded file' };

function status(s: CalSource): [string, boolean] {
  if (s.off) return ['Hidden', false];
  const c = cacheOf(s.id);
  if (!c) return ['Loading…', false];
  if (c.err) return [c.err, true];
  return [`${KIND[s.kind]} · ${c.events.length} event${c.events.length === 1 ? '' : 's'} · ${ago(c.at)}`, false];
}

export function CalendarSettings() {
  useCalendar();
  const [form, setForm] = useState<'' | 'ics' | 'notion'>('');
  const [f, setF] = useState<Record<string, string>>({});
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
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
        setMsg(`${file.name} isn't a calendar file.`);
        continue;
      }
      addSource({ kind: 'file', name: file.name.replace(/\.ics$/i, ''), ics: text });
      setMsg(`Added ${file.name}.`);
    }
  };

  return (
    <section>
      <h2>Calendars</h2>
      <p class="faint">Shown in Calendar next to your timed notes, on the PC wallpaper and the widget, each with its own soft highlight (tap the circle to change it). The list syncs to your other devices too.</p>

      {list.length > 0 && (
        <div class="srcs">
          {list.map((s) => {
            const [st, bad] = status(s);
            return (
              <div key={s.id} class={'src' + (s.off ? ' off' : '')}>
                <button
                  class={'hlswatch hl-' + hlOf(s.id)}
                  title="Highlight colour (tap to change)"
                  aria-label={`Highlight colour for ${s.name}: ${hlOf(s.id)}. Tap to change`}
                  onClick={() => putSource({ ...s, color: HLS[(HLS.indexOf(hlOf(s.id)) + 1) % HLS.length] })}
                />
                <div class="t">
                  <div>{s.name || KIND[s.kind]}</div>
                  <div class={'p' + (bad ? ' late' : '')}>{st}</div>
                </div>
                <button class="ghost faint" onClick={() => putSource({ ...s, off: !s.off || undefined })}>
                  {s.off ? 'Show' : 'Hide'}
                </button>
                <button class="icon" aria-label={`Remove ${s.name}`} onClick={() => confirm(`Remove “${s.name}”?`) && removeSource(s.id)}>
                  <Icon n="trash" s={18} />
                </button>
              </div>
            );
          })}
        </div>
      )}

      <div class="row">
        <button class={'ghost' + (form === 'ics' ? ' on' : '')} onClick={() => (setForm(form === 'ics' ? '' : 'ics'), setF({}), setMsg(''))}>
          Calendar link
        </button>
        <button class={'ghost' + (form === 'notion' ? ' on' : '')} onClick={() => (setForm(form === 'notion' ? '' : 'notion'), setF({}), setMsg(''))}>
          Notion
        </button>
        <label class="ghost btn">
          Upload .ics
          <input type="file" accept=".ics,text/calendar" multiple hidden onChange={(e) => upload((e.target as HTMLInputElement).files)} />
        </label>
        {list.length > 0 && (
          <button class="ghost faint" disabled={busy} onClick={async () => (setBusy(true), await refresh(), setBusy(false))}>
            {busy ? 'Refreshing…' : 'Refresh'}
          </button>
        )}
      </div>

      {form && (
        <form class="src-form" key={form} onSubmit={submit}>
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
              <p class="help">
                <b>Google:</b> calendar.google.com → Settings → pick the calendar → Integrate calendar → “Secret address in iCal format”.
                <br />
                <b>iCloud:</b> in Calendar, share the calendar as a Public Calendar and copy its webcal link.
                <br />
                <b>Outlook:</b> Settings → Calendar → Shared calendars → Publish → ICS link.
              </p>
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
              <p class="help">
                Make an internal integration at notion.so/profile/integrations and copy its secret. Then open your database → ••• → Connections → add the
                integration, and paste the database's link here.
              </p>
            </>
          )}
          <div class="row">
            <button class="ghost">Add</button>
            <button type="button" class="ghost faint" onClick={() => setForm('')}>
              Cancel
            </button>
          </div>
        </form>
      )}
      {msg && <p class="faint">{msg}</p>}

      <div class="row" style={{ marginTop: '14px' }}>
        <span class="faint grow">Week starts on</span>
        <div class="seg">
          {([1, 0] as const).map((d) => (
            <button key={d} class={calPrefs().weekStart === d ? 'on' : ''} onClick={() => setCalPrefs({ weekStart: d })}>
              {d ? 'Monday' : 'Sunday'}
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}
