/**
 * True inside the Android APK. The native bridge injects `window.Capacitor` before any
 * script runs, so we can detect it without bundling @capacitor/core into the web build.
 * Native plugins are only ever imported lazily behind this flag.
 */
export const native: boolean = !!(globalThis as any).Capacitor?.isNativePlatform?.();

const platform: string = (globalThis as any).Capacitor?.getPlatform?.() ?? 'web';
/** The Android app (widget, Google sign-in, crash reports and APK updates are Android-only for now). */
export const android = native && platform === 'android';
/** The iPhone app. */
export const ios = native && platform === 'ios';
