import { Sheet } from './Sheet';
import { atSlot, slotLabel, type Repeat, type Slot } from '../store';
import { presets, toLocalInput } from '../time';
import { requestNotify } from '../reminders';

interface Props {
  due?: number;
  repeat?: Repeat;
  slot?: Slot;
  onChange: (due: number | undefined, repeat: Repeat, slot?: Slot) => void;
  onClose: () => void;
}

const REPEATS: [Repeat, string][] = [
  ['', 'Once'],
  ['day', 'Daily'],
  ['week', 'Weekly'],
  ['month', 'Monthly'],
];
const SLOTS: (Slot | '')[] = ['', 'morning', 'afternoon', 'evening'];

/** Tomorrow at a slot. */
const tomorrow = (s: Slot) => atSlot(Date.now() + 864e5, s);

export function DuePicker({ due, repeat = '', slot, onChange, onClose }: Props) {
  const set = (d: number | undefined, r: Repeat = repeat, sl: Slot | undefined = slot) => {
    onChange(d, d ? r : '', d ? sl : undefined);
    if (d) requestNotify();
  };
  const pickSlot = (sl: Slot | '') => {
    const base = due ?? Date.now();
    if (!sl) return set(base, repeat, undefined);
    set(atSlot(base, sl), repeat, sl);
  };
  return (
    <Sheet onClose={onClose}>
      {(close) => (
        <>
          <div class="chips">
            {presets().map(([label, t]) => (
              <button key={label} class="chip" onClick={() => (set(t, repeat, undefined), close())}>
                {label}
              </button>
            ))}
            <button class="chip" onClick={() => (set(tomorrow('morning'), repeat, 'morning'), close())}>
              Tomorrow morning
            </button>
          </div>
          {slot ? (
            <input
              type="date"
              value={due ? toLocalInput(due).slice(0, 10) : ''}
              onChange={(e) => {
                const v = (e.target as HTMLInputElement).value;
                set(v ? atSlot(+new Date(v + 'T00:00'), slot) : undefined);
              }}
            />
          ) : (
            <input
              type="datetime-local"
              value={toLocalInput(due)}
              onChange={(e) => {
                const v = (e.target as HTMLInputElement).value;
                set(v ? +new Date(v) : undefined);
              }}
            />
          )}
          <div class="seg slot-seg">
            {SLOTS.map((sl) => (
              <button key={sl} class={(slot ?? '') === sl ? 'on' : ''} onClick={() => pickSlot(sl)}>
                {sl ? slotLabel(sl) : 'Exact'}
              </button>
            ))}
          </div>
          <div class="seg">
            {REPEATS.map(([r, label]) => (
              <button key={r} class={repeat === r ? 'on' : ''} disabled={!due} onClick={() => set(due, r)}>
                {label}
              </button>
            ))}
          </div>
          <div class="row end">
            {due && (
              <button class="ghost" onClick={() => (onChange(undefined, '', undefined), close())}>
                Clear
              </button>
            )}
            <button class="ghost" onClick={close}>
              Done
            </button>
          </div>
        </>
      )}
    </Sheet>
  );
}
