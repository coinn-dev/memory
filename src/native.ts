/**
 * True inside the Android APK. The native bridge injects `window.Capacitor` before any
 * script runs, so we can detect it without bundling @capacitor/core into the web build.
 * Native plugins are only ever imported lazily behind this flag.
 */
export const native: boolean = !!(globalThis as any).Capacitor?.isNativePlatform?.();
