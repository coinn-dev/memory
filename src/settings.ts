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
  /** When the Gemini key/model last changed here (synced so a new device gets them). */
  aiAt: number;
  /** Day of the last Drive snapshot made from this device. */
  backupDay: string;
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
};

let s: Settings = { ...defaults, ...JSON.parse(localStorage.getItem(KEY) || '{}') };
// The update address comes with each build: never keep an older build's one.
if (defaults.updateUrl) s.updateUrl = defaults.updateUrl;
const subs = new Set<() => void>();

export const settings = () => s;

export function setSettings(patch: Partial<Settings>) {
  if (('geminiKey' in patch || 'model' in patch) && !('aiAt' in patch)) patch = { ...patch, aiAt: Date.now() };
  s = { ...s, ...patch };
  localStorage.setItem(KEY, JSON.stringify(s));
  subs.forEach((f) => f());
  if ('theme' in patch) applyTheme();
}

export function applyTheme() {
  document.documentElement.dataset.theme = s.theme;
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
