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

/** Memory as a Chrome extension (Chromebooks): its own window, reminders, wallpaper and Google sign-in via Chrome. */
export const chromeExt: boolean = location.protocol === 'chrome-extension:' && !!(globalThis as any).chrome?.runtime?.id;
/** Google sign-in on this device: the Android app or the Chrome extension (the PC has its own). */
export const googleAuth = android || chromeExt;
