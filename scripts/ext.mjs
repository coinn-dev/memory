// Builds Memory for Chromebooks as a Chrome extension (dist-ext/), from the web build in dist/.
// Run after `npm run build` (the release script does both). Load dist-ext with "Load unpacked".
import { build } from 'vite';
import { cpSync, existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';

const pkg = JSON.parse(readFileSync('package.json', 'utf8'));
if (!existsSync('dist/index.html')) throw new Error('Run npm run build first.');
rmSync('dist-ext', { recursive: true, force: true });
cpSync('dist', 'dist-ext', { recursive: true });
rmSync('dist-ext/sw.js', { force: true }); // the web version's offline cache: an extension has its files already
cpSync('extension/icons', 'dist-ext/icons', { recursive: true });

await build({
  configFile: false,
  logLevel: 'warn',
  build: {
    outDir: 'dist-ext',
    emptyOutDir: false,
    copyPublicDir: false,
    target: 'es2022',
    lib: { entry: 'extension/background.ts', formats: ['es'], fileName: () => 'background.js' },
  },
});

const manifest = JSON.parse(readFileSync('extension/manifest.json', 'utf8'));
manifest.version = pkg.version;
writeFileSync('dist-ext/manifest.json', JSON.stringify(manifest, null, 2));
console.log(`Chromebook extension ${pkg.version}: dist-ext/`);
