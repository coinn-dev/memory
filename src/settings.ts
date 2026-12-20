import { useEffect, useState } from 'preact/hooks';

export interface Settings {
  theme: 'system' | 'light' | 'dark';
  geminiKey: string;
  model: string;
  ghToken: string;
  gistId: string;
  lastSync: number;
  syncError: string;
  updateUrl: string;
  /** Signed in with Google: notes sync through Memory's hidden folder in your Drive. */
  google: boolean;
  googleEmail: string;
  /** When the synced preferences (Gemini key/model, theme, week start) last changed here. */
  aiAt: number;
  /** Day of the last Drive snapshot made from this device. */
  backupDay: string;
  /** Bigger text and controls: 1, 1.15 or 1.3 (on top of the phone's own font size). */
  textSize: number;
  /** Stronger text and lines, for bright light or weaker eyesight. */
  contrast: boolean;
  /** App lock: SHA-256 of the PIN, '' = off. */
  lockHash: string;
  /** The three-card welcome has been seen. */
  toured: boolean;
  /** Calendar style on the widget, PC desk card and wallpaper (see CAL_STYLES). */
  calStyle: string;
  /** Minutes of heads-up before timed things (0 = none). */
  notifyAhead: number;
  /** A short summary of the day at 8:00. */
  morningBrief: boolean;
  /** Heads-ups for calendar events too. */
  notifyEvents: boolean;
  /** Android: the desk card as the wallpaper. */
  wallpaper: boolean;
  /** The first-start Gemini key question was answered (or put off). */
  keyAsked: boolean;
  /** Chromebook: the screen the wallpaper is made for ('' = all). */
  wallScreen: string;
  /** The button colour, as #rrggbb ('' = ink, the default). Syncs to your other devices. */
  accent: string;
  /** Private notes: the salt and check value for the password (synced; the password never is). */
  vaultSalt: string;
  vaultCheck: string;
  /** Leave the Private notes row out of Notes (open it from Settings instead). */
  privateHidden: boolean;
  /** The sign-in question was answered (or put off for good). */
  signInAsked: boolean;
}

const KEY = 'memory.settings';
const defaults: Settings = {
  theme: 'system',
  geminiKey: '',
  model: 'gemini-flash-latest',
  ghToken: '',
  gistId: '',
  lastSync: 0,
  syncError: '',
  updateUrl: import.meta.env.VITE_UPDATE_URL ?? '',
  google: false,
  googleEmail: '',
  aiAt: 0,
  backupDay: '',
  textSize: 1,
  contrast: false,
  lockHash: '',
  toured: false,
  calStyle: 'east',
  notifyAhead: 10,
  morningBrief: true,
  notifyEvents: true,
  wallpaper: false,
  keyAsked: false,
  wallScreen: '',
  accent: '',
  vaultSalt: '',
  vaultCheck: '',
  privateHidden: false,
  signInAsked: false,
};

let s: Settings = { ...defaults, ...JSON.parse(localStorage.getItem(KEY) || '{}') };
// The update address comes with each build: never keep an older build's one.
if (defaults.updateUrl) s.updateUrl = defaults.updateUrl;
const subs = new Set<() => void>();

export const settings = () => s;

export function setSettings(patch: Partial<Settings>) {
  // Synced preferences (Gemini key + model, theme): note when they changed so the newest wins everywhere.
  if (('geminiKey' in patch || 'model' in patch || 'theme' in patch || 'calStyle' in patch || 'accent' in patch) && !('aiAt' in patch)) patch = { ...patch, aiAt: Date.now() };
  s = { ...s, ...patch };
  localStorage.setItem(KEY, JSON.stringify(s));
  subs.forEach((f) => f());
  if ('theme' in patch || 'textSize' in patch || 'contrast' in patch || 'accent' in patch) applyTheme();
}

export function applyTheme() {
  const r = document.documentElement;
  r.dataset.theme = s.theme;
  r.dataset.contrast = s.contrast ? 'high' : '';
  // zoom scales text and tap targets together, so nothing gets cramped
  (r.style as any).zoom = s.textSize && s.textSize !== 1 ? String(s.textSize) : '';
  const a = /^#[0-9a-f]{6}$/i.test(s.accent) ? s.accent : '';
  if (a) {
    r.style.setProperty('--accent', a);
    r.style.setProperty('--on-accent', onAccent(a));
  } else {
    r.style.removeProperty('--accent');
    r.style.removeProperty('--on-accent');
  }
}

/** Text on the button colour: white on dark colours, near-black on light ones. */
export function onAccent(hex: string) {
  const n = parseInt(hex.slice(1), 16);
  const lin = (c: number) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  const L = 0.2126 * lin((n >> 16) & 255) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255);
  return L > 0.36 ? '#111111' : '#ffffff';
}

/** Ready-made button colours: [name, colour]. The first is ink (no colour). */
export const ACCENTS: [string, string][] = [
  ['Ink', ''],
  ['Red', '#c0342a'],
  ['Indigo', '#33558c'],
  ['Teal', '#22808c'],
  ['Green', '#3d7d4d'],
  ['Gold', '#b8860b'],
  ['Plum', '#7d4277'],
];

/** Called whenever a setting changes. */
export const subscribeSettings = (f: () => void) => (subs.add(f), () => void subs.delete(f));

export function useSettings(): Settings {
  const [, set] = useState(0);
  useEffect(() => {
    const f = () => set((v) => v + 1);
    subs.add(f);
    return () => void subs.delete(f);
  }, []);
  return s;
}

/** Calendar styles from different traditions: same dates and events, each with its own calendar, script and holy days. */
export const CAL_STYLES: [string, string, string][] = [
  ['east', 'East Asian', 'Lunar date and solar terms, in red'],
  ['simple', 'Simple', 'Just the date, week and day of the year'],
  ['christian', 'Christian', 'Liturgical seasons and colours, Easter and feasts'],
  ['islamic', 'Islamic', 'Hijri date (Umm al-Qura), Ramadan and Eids, Friday'],
  ['hebrew', 'Hebrew', 'Hebrew date, Shabbat and the festivals'],
  ['hindu', 'Hindu', 'Saka date in Devanagari, Sankranti'],
  ['buddhist', 'Buddhist', 'Buddhist Era and Uposatha moon days'],
];
