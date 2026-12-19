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
