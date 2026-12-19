import { android as native } from './native'; // crash reports are Android-only

/*
 * Crash breadcrumbs. Each startup step (and any JS error) is written straight to the phone's storage
 * by the native side, so if the app dies, the crash report says what it was doing. If the last two
 * starts never got going, the app starts in safe mode: no sync, calendars, widget or updates.
 */

let plugin: any;
async function p(): Promise<{ x: any } | null> {
  if (!native) return null;
  if (!plugin) {
    const { registerPlugin } = await import('@capacitor/core');
    plugin = registerPlugin('Diag');
  }
  // Wrapped: a Capacitor plugin can't be returned from an async function (awaiting it calls the plugin's
  // made-up `then` method and never settles).
  return { x: plugin };
}

export function mark(step: string) {
  p()
    .then((w) => w?.x.mark({ s: step.slice(0, 300) }))
    .catch(() => {});
}

/** Returns true when this start should be in safe mode. */
export async function diagStart(): Promise<boolean> {
  addEventListener('error', (e) => mark('JS error: ' + (e.message || e.type) + (e.filename ? ` @${e.filename.split('/').pop()}:${e.lineno}` : '')));
  addEventListener('unhandledrejection', (e) => mark('JS promise error: ' + String((e as PromiseRejectionEvent).reason?.message ?? (e as PromiseRejectionEvent).reason)));
  try {
    const x = (await p())?.x;
    if (!x) return false;
    const r = await Promise.race([x.start(), new Promise((res) => setTimeout(() => res({ safe: false }), 1500))]);
    return !!(r as any)?.safe;
  } catch {
    return false;
  }
}
