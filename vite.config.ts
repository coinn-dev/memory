import { defineConfig, type Plugin } from 'vite';
import preact from '@preact/preset-vite';
import { readFileSync } from 'node:fs';

const pkg = JSON.parse(readFileSync('./package.json', 'utf8'));

// Emits a ~1 KB service worker that precaches exactly the files of this build.
// No Workbox runtime: offline web/desktop support with zero main-bundle cost.
function tinySW(): Plugin {
  return {
    name: 'tiny-sw',
    apply: 'build',
    generateBundle(_, bundle) {
      const files = ['./', './icon.svg', './manifest.webmanifest', ...Object.keys(bundle).map((f) => './' + f)];
      const v = `${pkg.version}-${Date.now().toString(36)}`;
      const src = `const C='memory-${v}',F=${JSON.stringify(files)};
self.addEventListener('install',e=>{e.waitUntil(caches.open(C).then(c=>c.addAll(F)));self.skipWaiting()});
self.addEventListener('activate',e=>{e.waitUntil(caches.keys().then(k=>Promise.all(k.filter(n=>n!==C).map(n=>caches.delete(n)))).then(()=>self.clients.claim()))});
self.addEventListener('fetch',e=>{const r=e.request;if(r.method!=='GET'||new URL(r.url).origin!==location.origin)return;
e.respondWith(r.mode==='navigate'?fetch(r).catch(()=>caches.match('./')):caches.match(r).then(m=>m||fetch(r)))});`;
      this.emitFile({ type: 'asset', fileName: 'sw.js', source: src });
    },
  };
}

export default defineConfig({
  base: './',
  plugins: [preact(), tinySW()],
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
    __NATIVE_VERSION__: JSON.stringify(pkg.version), // one number for everything
  },
  build: {
    target: 'es2022',
    cssMinify: true,
    modulePreload: { polyfill: false },
    reportCompressedSize: true,
  },
});
