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
};

let s: Settings = { ...defaults, ...JSON.parse(localStorage.getItem(KEY) || '{}') };
// The update address comes with each build: never keep an older build's one.
if (defaults.updateUrl) s.updateUrl = defaults.updateUrl;
const subs = new Set<() => void>();

export const settings = () => s;

export function setSettings(patch: Partial<Settings>) {
  // Synced preferences (Gemini key + model, theme): note when they changed so the newest wins everywhere.
  if (('geminiKey' in patch || 'model' in patch || 'theme' in patch) && !('aiAt' in patch)) patch = { ...patch, aiAt: Date.now() };
  s = { ...s, ...patch };
  localStorage.setItem(KEY, JSON.stringify(s));
  subs.forEach((f) => f());
  if ('theme' in patch || 'textSize' in patch || 'contrast' in patch) applyTheme();
}

export function applyTheme() {
  const r = document.documentElement;
  r.dataset.theme = s.theme;
  r.dataset.contrast = s.contrast ? 'high' : '';
  // zoom scales text and tap targets together, so nothing gets cramped
  (r.style as any).zoom = s.textSize && s.textSize !== 1 ? String(s.textSize) : '';
}

export function useSettings(): Settings {
  const [, set] = useState(0);
  useEffect(() => {
    const f = () => set((v) => v + 1);
    subs.add(f);
    return () => void subs.delete(f);
  }, []);
  return s;
}
