import { useState } from 'preact/hooks';
import { setSettings } from '../settings';

const CARDS: [string, string][] = [
  ['Today', 'Your day on one page: the next three things, and a quiet pencil note when something slips. Tick things off right there.'],
  ['Just type', 'Write "dentist tue 3pm" and Memory sets the time. Hold + to talk instead, and the assistant turns what you say into notes.'],
  ['Everywhere', 'Sign in with Google in Settings to keep your notes, calendars and preferences on every phone and PC. Add the widget to your home screen.'],
];

/** Three cards on first launch, then never again. */
export function Tour() {
  const [i, setI] = useState(0);
  const done = () => setSettings({ toured: true });
  const [title, text] = CARDS[i];
  return (
    <div class="tour" role="dialog" aria-modal="true" aria-labelledby="tour-t">
      <div class="tour-card" key={i}>
        <p class="tour-step">
          {i + 1} of {CARDS.length}
        </p>
        <h2 id="tour-t">{title}</h2>
        <p>{text}</p>
        <div class="row">
          <button class="ghost faint" onClick={done}>
            Skip
          </button>
          <div class="grow" />
          <button class="pill solid" onClick={() => (i < CARDS.length - 1 ? setI(i + 1) : done())}>
            {i < CARDS.length - 1 ? 'Next' : 'Start'}
          </button>
        </div>
      </div>
    </div>
  );
}

/**
 * Before Memory is first used: the Gemini key that powers the assistant, talking to add notes and
 * planning. Free from Google AI Studio. Skipping is fine (it also comes over when you sign in to sync).
 */
export function KeyAsk() {
  const [key, setKey] = useState('');
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
  const save = async (e: Event) => {
    e.preventDefault();
    const k = key.trim();
    if (!k) return setMsg('Paste your key first');
    setBusy(true);
    setMsg('Checking…');
    try {
      const { listModels } = await import('../gemini');
      await listModels(k);
      setSettings({ geminiKey: k, keyAsked: true });
    } catch (err: any) {
      setMsg("That key didn't work: " + (err?.message ?? err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class="tour" role="dialog" aria-modal="true" aria-labelledby="key-t">
      <form class="tour-card" onSubmit={save}>
        <p class="tour-step">Before you start</p>
        <h2 id="key-t">Your Gemini key</h2>
        <p>
          Memory's assistant runs on Google Gemini with your own free key: it plans your day, turns what you say into notes and links tasks to what they need.
        </p>
        <p>
          <a href="https://aistudio.google.com/apikey" target="_blank" rel="noopener">
            Get a free key at aistudio.google.com/apikey
          </a>
          , press <b>Create API key</b>, copy it and paste it here.
        </p>
        <label class="field">
          <span>Gemini API key</span>
          <input type="password" value={key} onInput={(e) => setKey((e.target as HTMLInputElement).value)} placeholder="AIza…" autocomplete="off" autofocus />
        </label>
        {msg && <p class="faint">{msg}</p>}
        <div class="row">
          <button type="button" class="ghost faint" onClick={() => setSettings({ keyAsked: true })}>
            Later
          </button>
          <div class="grow" />
          <button class="pill solid" disabled={busy}>
            Continue
          </button>
        </div>
      </form>
    </div>
  );
}
