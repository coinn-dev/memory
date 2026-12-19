/// <reference types="vite/client" />
declare const __APP_VERSION__: string;
declare const __NATIVE_VERSION__: string;

interface ImportMetaEnv {
  readonly VITE_UPDATE_URL?: string;
}
