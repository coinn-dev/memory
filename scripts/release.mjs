// One command release: builds the web app, the signed APK and the OTA bundle on this PC, then publishes
// them as a GitHub release. Installed phones find it by themselves and update quietly.
//
//   npm run release              build + publish
//   npm run release -- --local   build only (nothing published)
//
// Releases go to the project in release.config.json ("repo", public, so phones can download). "mirror"
// lists older addresses that installed apps may still read; each release is copied there too.
// First time only: installs GitHub's command-line tool if it's missing and opens a browser to sign in.
//
// One version number for everything: each release gets the next number (package.json "version"), shown
// the same on phones, PCs and GitHub. The script notices by itself when the Android shell changed (its
// code, plugins or build settings); only then are phones asked to install the new APK. Otherwise they
// update silently.
import { execSync } from 'node:child_process';
import { createHash, createPrivateKey, sign as cryptoSign } from 'node:crypto';
import { statSync } from 'node:fs';
import { copyFileSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const root = join(import.meta.dirname, '..');
process.chdir(root);
const local = process.argv.includes('--local');
const pkg = JSON.parse(readFileSync('package.json', 'utf8'));
const run = (cmd, env = {}, cwd = root) => execSync(cmd, { stdio: 'inherit', cwd, env: { ...process.env, ...env } });
const quiet = (cmd) => execSync(cmd, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
const ok = (cmd) => {
  try {
    quiet(cmd);
    return true;
  } catch {
    return false;
  }
};

// 1. Where updates live: a public GitHub project that only holds release downloads.
const cfgFile = 'release.config.json';
let cfg = existsSync(cfgFile) ? JSON.parse(readFileSync(cfgFile, 'utf8')) : {};

function ghPath() {
  if (ok('gh --version')) return 'gh';
  const exe = join(process.env.ProgramFiles ?? 'C:/Program Files', 'GitHub CLI', 'gh.exe');
  if (existsSync(exe)) return `"${exe}"`;
  console.log('\nInstalling GitHub CLI (one time)…');
  run('winget install --id GitHub.cli -e --source winget --accept-package-agreements --accept-source-agreements');
  if (existsSync(exe)) return `"${exe}"`;
  throw new Error('GitHub CLI was installed. Close this window, open PowerShell again in this folder, and run npm run release again.');
}

let gh = '';
if (!local) {
  gh = ghPath();
  if (!ok(`${gh} auth status`)) {
    console.log('\nSigning in to GitHub (one time). Press Enter, then approve in the browser with the code shown here.');
    run(`${gh} auth login --hostname github.com --git-protocol https --web`);
  }
  if (!cfg.repo) {
    const owner = quiet(`${gh} api user --jq .login`);
    const repo = `${owner}/memory`;
    if (!ok(`${gh} repo view ${repo}`)) {
      run(`${gh} repo create ${repo} --public --add-readme --description "Memory: a quiet notes app and paper calendar for Android and Windows."`);
    }
    cfg = { repo };
    writeFileSync(cfgFile, JSON.stringify(cfg, null, 2) + '\n');
    console.log(`Updates will be published to https://github.com/${repo}/releases`);
  }
}
const latest = cfg.repo ? `https://github.com/${cfg.repo}/releases/latest/download` : '';
const updateUrl = latest ? `${latest}/update.json` : '';
if (!updateUrl) console.log('\n(No update address yet: this build won\'t look for updates. Run npm run release once without --local.)');

// 1b. Every published release needs a newer web version than the one phones already have.
let version = pkg.version;
const n = (v) => String(v).split('.').map(Number);
const cmp = (a, b) => n(a)[0] - n(b)[0] || n(a)[1] - n(b)[1] || n(a)[2] - n(b)[2];
if (!local && updateUrl) {
  // the newest version any installed app could have (the main address and the older ones)
  let live = '0.0.0';
  for (const repo of [cfg.repo, ...(cfg.mirror ?? [])]) {
    try {
      const v = (await (await fetch(`https://github.com/${repo}/releases/latest/download/update.json`, { cache: 'no-store' })).json())?.version;
      if (v && cmp(v, live) > 0) live = v;
    } catch {}
  }
  if (cmp(version, live) <= 0 && live !== '0.0.0') {
    const [a, b, c] = n(live);
    version = `${a}.${b}.${c + 1}`;
    pkg.version = version;
    writeFileSync('package.json', JSON.stringify(pkg, null, 2) + '\n');
    console.log(`Web version raised to ${version} (phones have ${live}).`);
  }
}

// 1c. Did the Android shell change since it was last published? (Its code, resources, build settings,
//     Capacitor setup and native plugins.) If so, this release's number becomes the APK phones must install.
function walk(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const f of readdirSync(dir)) {
    const p = join(dir, f);
    if (/[\\/]assets[\\/]public$|capacitor\.(config|plugins)\.json$|[\\/]build$/.test(p)) continue;
    statSync(p).isDirectory() ? walk(p, out) : out.push(p);
  }
  return out;
}
const fp = createHash('sha256');
for (const f of [...walk('android/app/src/main'), 'android/app/build.gradle', 'android/build.gradle', 'android/variables.gradle', 'android/app/proguard-rules.pro', 'capacitor.config.ts'].filter(existsSync).sort()) {
  fp.update(f.replace(/\\/g, '/'));
  fp.update(readFileSync(f, 'utf8').replace(/\r\n/g, '\n'));
}
fp.update(JSON.stringify(Object.entries({ ...pkg.dependencies }).filter(([k]) => /capacitor|capgo/.test(k)).sort()));
const nativeHash = fp.digest('hex').slice(0, 16);
const nativeChanged = cfg.native?.hash !== nativeHash;
const nativeRelease = nativeChanged ? version : cfg.native.version;
console.log(nativeChanged ? `Android shell changed: phones will be asked to install ${version}.` : `Android shell unchanged since ${nativeRelease}: phones update silently.`);

// 2. Web build, with the update address baked in
run('npm run build', { VITE_UPDATE_URL: updateUrl });
run('node scripts/ext.mjs'); // the Chromebook version (a Chrome extension) from the same build

// 3. Signed APK (Java + Android SDK from Android Studio)
const jdk = process.env.JAVA_HOME || join(homedir(), '.jdks', 'jbr-21.0.11');
const sdk = process.env.ANDROID_HOME || join(process.env.LOCALAPPDATA ?? '', 'Android', 'Sdk');
const props = Object.fromEntries(
  readFileSync('android/keystore.properties', 'utf8').split(/\r?\n/).filter((l) => l.includes('=')).map((l) => [l.slice(0, l.indexOf('=')), l.slice(l.indexOf('=') + 1)]),
);
const [ma, mi, pa] = n(version);
run('npx cap sync android');
run(`"${join(root, 'android', 'gradlew.bat')}" assembleRelease --no-daemon -q`, {
  JAVA_HOME: jdk,
  ANDROID_HOME: sdk,
  VERSION_NAME: version,
  VERSION_CODE: String(ma * 10000 + mi * 100 + pa),
  KEYSTORE_FILE: join(root, 'android', props.storeFile),
  KEYSTORE_PASSWORD: props.storePassword,
  KEY_ALIAS: props.keyAlias,
  KEY_PASSWORD: props.keyPassword,
}, join(root, 'android'));
mkdirSync('release', { recursive: true });
const apk = `release/Memory-${version}.apk`;
copyFileSync('android/app/build/outputs/apk/release/app-release.apk', apk);
// Keep the name map that turns a crash report from this build back into readable code.
const map = 'android/app/build/outputs/mapping/release/mapping.txt';
if (existsSync(map)) copyFileSync(map, `release/mapping-${version}.txt`);

// 4. OTA bundle (zip of the web build) + update.json
const out = 'release/publish';
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const zip = `bundle-${version}.zip`;
const files = readdirSync('dist').map((f) => `"${f}"`).join(' ');
const tar = join(process.env.SystemRoot ?? 'C:/Windows', 'System32', 'tar.exe');
run(`"${tar}" -a -c -f "${join(root, out, zip)}" ${files}`, {}, join(root, 'dist')); // Windows tar: zip with forward-slash paths
copyFileSync(apk, `${out}/Memory.apk`);
// Chromebook: the extension in a folder called Memory, zipped
rmSync('release/chromebook', { recursive: true, force: true });
mkdirSync('release/chromebook', { recursive: true });
cpSync('dist-ext', 'release/chromebook/Memory', { recursive: true });
run(`"${tar}" -a -c -f "${join(root, out, 'Memory-chromebook.zip')}" Memory`, {}, join(root, 'release', 'chromebook'));
// The newest PC build in release/ (Memory.exe or Memory-X.Y.Z.exe), by the version written inside it.
const exeVersion = (f) => /MEMORY_EXE_VERSION=([0-9.]+);/.exec(readFileSync(f).toString('latin1'))?.[1];
const exes = readdirSync('release')
  .filter((f) => /^Memory(-[0-9.]+)?\.exe$/.test(f))
  .map((f) => ({ f: `release/${f}`, v: exeVersion(`release/${f}`) }))
  .filter((x) => x.v)
  .sort((a, b) => cmp(b.v, a.v));
if (exes.length) copyFileSync(exes[0].f, `${out}/Memory.exe`);
const tag = `v${version}`;
const here = cfg.repo ? `https://github.com/${cfg.repo}/releases/download/${tag}` : '';
// The PC app updates itself too: its version is read from inside Memory.exe (so a stale exe is never offered).
const pc = {};
if (existsSync(`${out}/Memory.exe`)) {
  const bin = readFileSync(`${out}/Memory.exe`);
  const m = /MEMORY_EXE_VERSION=([0-9.]+);/.exec(bin.toString('latin1'));
  if (m) Object.assign(pc, { exe: m[1], exeUrl: `${here}/Memory.exe`, exeSha256: createHash('sha256').update(bin).digest('hex') });
}
// The phone's updater only installs a bundle whose SHA-256 matches this.
const checksum = createHash('sha256').update(readFileSync(join(root, out, zip))).digest('hex');
const manifest = { version, url: `${here}/${zip}`, checksum, native: nativeRelease, apk: `${here}/Memory.apk`, chromebook: `https://github.com/${cfg.repo}/releases/latest/download/Memory-chromebook.zip`, ...pc };
// Signed with the key kept only on this PC (update-signing.pem, never uploaded). Memory 1.3.17 and later
// install an update only when this signature checks out. The plain fields stay for older versions.
const keyFile = join(root, 'update-signing.pem');
if (!existsSync(keyFile)) throw new Error('update-signing.pem is missing from the project folder. Without it Memory can\'t sign updates (restore it from your backup).');
const signed = JSON.stringify(manifest);
const sig = cryptoSign(null, Buffer.from(signed), createPrivateKey(readFileSync(keyFile))).toString('base64');
writeFileSync(`${out}/update.json`, JSON.stringify({ ...manifest, signed, sig }, null, 2));

if (local) {
  console.log(`\nBuilt Memory ${version}: ${apk} and the update bundle (not published).`);
} else {
  // 4b. Save the code to GitHub first, so the release (and the iPhone build GitHub makes from it) matches it.
  if (existsSync('.git')) {
    try {
      run('git add -A');
      if (quiet('git status --porcelain')) run(`git commit -q -m "Memory ${version}"`);
      run('git pull -q --rebase --autostash'); // pick up anything added on GitHub first
      run('git push -q');
    } catch {
      console.log('(Could not push the code to GitHub; the release goes out anyway.)');
    }
  }

  // 5. Publish: one release per version; "latest" is what phones read. Older addresses get a copy.
  //    GitHub then builds the iPhone app (Memory.ipa) for it and adds it to the release (.github/workflows/iphone.yml).
  const assets = readdirSync(out).map((f) => `"${join(out, f)}"`).join(' ');
  for (const repo of [cfg.repo, ...(cfg.mirror ?? [])]) {
    if (ok(`${gh} release view ${tag} --repo ${repo}`)) run(`${gh} release delete ${tag} --repo ${repo} --yes --cleanup-tag`);
    run(`${gh} release create ${tag} ${assets} --repo ${repo} --title "Memory ${version}" --notes "${nativeChanged ? 'Phones: tap Install when Memory asks.' : 'Phones and PCs update by themselves.'}" --latest`);
    // Tidy up: keep the last 5 releases online (phones only ever read the latest).
    try {
      const tags = JSON.parse(quiet(`${gh} release list --repo ${repo} --limit 100 --json tagName,createdAt`))
        .sort((a, b) => b.createdAt.localeCompare(a.createdAt))
        .slice(5)
        .map((r) => r.tagName);
      for (const t of tags) quiet(`${gh} release delete ${t} --repo ${repo} --yes --cleanup-tag`);
    } catch {}
  }
  if (nativeChanged) {
    cfg.native = { hash: nativeHash, version };
    writeFileSync(cfgFile, JSON.stringify(cfg, null, 2) + '\n');
  }
  console.log(`\nReleased ${version}. Phones update by themselves.`);
  console.log(`First install on a new phone: https://github.com/${cfg.repo}/releases/latest/download/Memory.apk`);
  console.log(`iPhone (Memory.ipa) is being built by GitHub and appears on the release in about 5 minutes.`);
}
