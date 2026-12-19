import type { CapacitorConfig } from '@capacitor/cli';

const config: CapacitorConfig = {
  appId: 'app.memory.notes',
  appName: 'Memory',
  webDir: 'dist',
  android: {
    // Keep the APK lean: no WebView debugging in release.
    webContentsDebuggingEnabled: false,
  },
  plugins: {
    CapacitorUpdater: {
      // Self-hosted OTA: the app decides when to download (see src/ota.ts).
      autoUpdate: false,
      statsUrl: '',
      appReadyTimeout: 10000,
      resetWhenUpdate: true,
    },
  },
};

export default config;
