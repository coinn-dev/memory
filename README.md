# Memory

A quiet notes app and paper calendar for Android and Windows. Your day on one page, your notes on every device.

**Download the latest version**

| | |
|---|---|
| **Android phone** | [Memory.apk](https://github.com/coinn-dev/memory/releases/latest/download/Memory.apk) |
| **Windows PC** | [Memory.exe](https://github.com/coinn-dev/memory/releases/latest/download/Memory.exe) |
| **Chromebook** | [Memory.apk](https://github.com/coinn-dev/memory/releases/latest/download/Memory.apk) (see [Install on Chromebook](#install-on-chromebook)) |
| **iPhone** (with AltStore) | [Memory.ipa](https://github.com/coinn-dev/memory/releases/latest/download/Memory.ipa) |

All versions: [Releases](https://github.com/coinn-dev/memory/releases)

---

## Install on Android

1. On your phone, open the **Memory.apk** link above. Chrome downloads it.
2. Tap the download when it finishes (or find it in **Files → Downloads**).
3. If Android asks, allow **Install unknown apps** for Chrome (or Files), then go back.
4. Tap **Install**, then **Open**.

Android may show a Play Protect message because Memory isn't from the Play Store. Choose **Install anyway**.

**Add the widget:** long-press an empty spot on your home screen → **Widgets** → **Memory**, and drag it out. Tap **日 Day / 月 Month** on it to switch between today's page and the month.

**Updates:** Memory updates itself quietly in the background. When a bigger update needs Android's permission, the app shows **"new version, tap to install"**. Your notes stay.

## Install on Chromebook

Chromebooks (and Chromebook Plus) run the Android version of Memory. Installing it takes a few one-time steps, because Memory isn't from the Play Store.

1. **Turn on Linux.** Settings → About ChromeOS → Developers → Linux development environment → **Set up**, and follow the steps (about 5 minutes).
2. **Allow Android installs.** On the same page, open **Develop Android apps** and switch on **Enable ADB debugging**. The Chromebook restarts.
   ChromeOS may warn that this (or switching it off again later) resets the Chromebook, so back up anything that's only stored on it first.
3. **Download Memory.** Open the [Memory.apk](https://github.com/coinn-dev/memory/releases/latest/download/Memory.apk) link in Chrome. Then, in the **Files** app, drag **Memory.apk** from Downloads into **Linux files**.
4. **Install it.** Open the **Terminal** app, choose **Penguin**, and paste these lines one at a time (Ctrl+Shift+V pastes):
   ```
   sudo apt install -y adb
   adb connect arc
   adb install Memory.apk
   ```
   After `adb connect arc` a box asks to allow debugging: tick **Always allow** and press **Allow**, then run the last line. It ends with **Success**.
5. **Open Memory** from the launcher, then in **Settings → Sync** sign in with Google to bring your notes over.

**Wallpaper:** in **Calendar settings**, turn on **Wallpaper** to put today's page, the month and what's coming up on your desktop, like Memory on Windows. It keeps itself current.

**Keyboard:** Ctrl+N new note, Ctrl+K or Ctrl+F search, Ctrl+1–5 switch tabs, Esc closes a note.

There's no home-screen widget on ChromeOS; the wallpaper does that job. **Updates** install by themselves, like on a phone, so you only need the terminal once.

## Install on iPhone

iPhones can't install apps from a link (yet), so Memory goes on through **AltStore**, a free installer that uses your own Apple ID.

1. On a Windows PC or Mac, install **AltServer** from [altstore.io](https://altstore.io) and follow its steps to put **AltStore** on the iPhone (iPhone plugged in by cable the first time).
2. On the iPhone, open the **Memory.ipa** link above in Safari and download it.
3. In **AltStore → My Apps → +**, pick **Memory.ipa** from Files.
4. If iOS asks, go to **Settings → General → VPN & Device Management** and trust your Apple ID.

With a free Apple ID, apps from AltStore stop opening after **7 days** unless they're refreshed: keep AltServer running on the computer on the same Wi-Fi and AltStore refreshes Memory by itself. Once it's installed, Memory's own updates arrive silently like on Android.

On iPhone there's no home screen widget yet, and sync uses the GitHub option (Settings → Sync → Advanced) for now.

## Install on Windows

1. Download **Memory.exe** from the link above.
2. Move it to a folder of its own that you'll keep, for example `Documents\Memory`. (Memory updates itself in that folder.)
3. Double-click it. If Windows shows **"Windows protected your PC"**, click **More info → Run anyway**. This appears because the app isn't signed by a big publisher.

**Optional:** in Memory's **Settings → Wallpaper**, choose **On** to put the paper calendar on your desktop. It keeps itself current and starts with Windows.

**Updates:** Memory checks for new versions by itself. When one has downloaded, a **Restart for 1.x** button appears in the side menu.

## Sync your notes between devices

Open **Settings → Sync** on each device and sign in the same way on all of them. Your notes then stay in step on every phone and PC, even when the others are switched off. Each device also keeps a full copy and works offline.

Two devices can't overwrite each other's work: if you change the same note in two places before they sync, the newer version wins and the other is kept as a **"(conflict copy)"** note.

## Your notes are yours

- There are no accounts with us and no servers of ours. Notes stay on your devices, plus your own sync storage if you turn sync on.
- **Export as text** (phone: **Settings → More settings → Data**; PC: **Settings → Data**) saves every note as plain text you can keep anywhere.
- This project holds the app's code and downloads. It never contains anyone's notes or data.

## If something goes wrong

If Memory ever stops unexpectedly, it shows a **crash report** the next time it opens, with a **Copy** button. The report contains no notes.

---

## For developers

A hyper‑minimal, offline‑first notes app. Five places: **Home · Calendar · Notes · AI · Settings**.

- **Any list type**: text, checklist, bullets, numbered. Switch between them anytime and content converts.
- **Timed**: every note *and* every list item can have a due time, repeat (daily/weekly/monthly) and a notification.
- **Personal assistant**: Gemini with your notes, calendars and an **About me** note it keeps (routines, people, preferences). It plans days in real free time, reschedules, splits tasks, searches the web, and every change has **Undo** / Redo. Uses your own API key.
- **Colours, times of day, spare notes**: pick a dot colour per note (red = important); each calendar gets its own soft highlight; use Morning / Afternoon / Evening instead of an exact time; put undated someday notes on the **Spare** list; write notes onto any calendar event.
- **Android widget**: today and the next days, a small month with coloured dots and your spare notes, on paper. Tick things off on it; every tap opens Memory.
- **Calendar**: a month view of your timed notes and items next to your calendars: any iCal / webcal link
  (Google's "secret address", iCloud public calendars, Outlook), a **Notion** database, or an uploaded **.ics** file.
  Recurring events, exceptions and time zones are expanded on the device. The list of calendars syncs too.
- **Ramble** (phone): tap the mic, talk freely, tap Done. Gemini transcribes it and saves every task and reminder as
  notes with due times (with Undo), so they show up in Calendar, reminders and on the PC wallpaper.
- **Wallpaper** (PC): memory.exe draws this month and your next days onto the Windows wallpaper and keeps it current
  (Settings → Wallpaper). A tiny background mode (`memory.exe --background`, no window) starts with Windows, pulls
  phone changes from sync every 5 minutes, refreshes calendars every 15, and redraws when anything changes.
  Turning it off puts your previous wallpaper back.
- **Offline**: everything lives in IndexedDB on the device; the web build is cached by a service worker.
- **Sync**: Sign in with Google on each device. Notes live in Memory's hidden app folder in your own Google Drive (scope `drive.appdata`: nothing else in your Drive). Per note the newest edit wins; if two devices changed the same note before syncing, the other version is kept as a "(conflict copy)"; an edit beats a delete; one snapshot a day is kept for 30 days and can be restored from Settings. The older GitHub Gist sync still works under Settings → Sync → Advanced.
- **Android APK + OTA**: web‑layer updates install over the air from GitHub releases, so no reinstall is needed.

**Weight:** ~16.6 KB JS + 2.3 KB CSS gzipped. Preact, raw IndexedDB, a 1 KB generated service worker,
system fonts, inline SVG icons. Native plugins are loaded lazily and only inside the APK.

### Develop

```sh
npm install
npm run dev        # http://localhost:5173
npm run build      # → dist/
```

### Set up the app

1. **Gemini**: get a key at <https://aistudio.google.com/apikey> → Settings → AI. "Test key & load models" lists the models you can use (the default is `gemini-flash-latest`).
2. **Sync**: Settings → Sync → Sign in with Google, on each device. (One-time developer setup: a Google Cloud project with the Drive API, an Android OAuth client for `app.memory.notes` + the release key's SHA-1, and a Desktop OAuth client saved as `google-oauth.json` in this folder; the desktop build bakes it in.)
3. **Reminders**: Settings → Enable notifications (Android asks on the first timed item).
4. **Calendars**: Settings → Calendars → *Calendar link* (Google: Settings → your calendar → Integrate calendar →
   "Secret address in iCal format"; iCloud: share as a Public Calendar) or *Notion* (internal integration secret from
   notion.so/profile/integrations, then add the integration to the database under ••• → Connections). On the PC you can
   also drop `.ics` files onto the window. Google Keep has no API for personal accounts, so it can't be connected.
5. **Wallpaper** (PC): Settings → Wallpaper → On (Preview shows it first).

### Release: APK + OTA (GitHub Releases)

Everything builds on this PC (Android Studio's Java + SDK) and is published as a release of this project
(`coinn-dev/memory`). Older installs read `coinn-dev/memory-updates`, so each release is copied there too
(`mirror` in `release.config.json`); drop it once every device is on a newer version.

```sh
npm run release              # build web + signed APK + OTA bundle, publish a GitHub release
npm run release -- --local   # build only
```

First run: installs GitHub CLI if needed (winget), signs in through the browser (`gh auth login`), and creates
the project (saved in `release.config.json`). Each release has `update.json`, `bundle-X.Y.Z.zip`, `Memory.apk`
and `Memory.exe`; phones read `releases/latest/download/update.json`. The last 5 releases are kept.

- **Phone, first time:** install `release/Memory-<nativeVersion>.apk` from a build that knows the address
  (any build after the first published release), or open `https://github.com/coinn-dev/memory/releases/latest/download/Memory.apk`.
- **Updates:** just `npm run release` (the web version goes up by itself). Phones download the new bundle in the
  background and apply it the next time the app is reopened. A version that fails to start rolls back and is never
  downloaded again; older versions are deleted from the phone once the new one has run properly twice.
- **Native/Android changes** (plugins, `android/`): also bump `nativeVersion`; the app offers the new APK.

**Signing key:** `android/memory-release.jks` + `android/keystore.properties`. Back them up somewhere safe (not git):
lose them and phones must uninstall (losing local notes not yet synced) before a new APK installs.

### Windows .exe (native)

`desktop/` is a separate **native Rust app** (egui). No browser engine and no web content: it draws its own UI
on the GPU and uses Windows' own fonts (Segoe UI) and TLS (SChannel), so nothing heavy is bundled.
It reads and writes the **same notes JSON** as the phone app, so the two sync through the same Drive folder (or Gist).

```sh
cd desktop
cargo test              # model, time, sync merge, Gemini parsing
cargo build --release   # → target/release/memory.exe
```

On Linux CI, `WINDIR` can point at a folder with stand-in fonts (segoeui.ttf etc.) for the UI tests.

Tip: keep Rust's multi‑GB build folder out of OneDrive:
`$env:CARGO_TARGET_DIR="$env:LOCALAPPDATA\memory-native\target"`.
Notes live in `%APPDATA%\Memory\notes.json`. Reminders show as Windows notifications while the app is open.
Import a backup by dropping the `.json` file onto the window. `npm run release` also publishes it at `<site>/downloads/Memory.exe`.

### Web (PWA)

`npm run build` makes a web version in `dist/` that can be hosted anywhere and installed from Chrome/Edge. It works offline after the first visit.

### Layout

```
src/
  store.ts      notes model + IndexedDB + subscriptions
  time.ts       due/repeat math, formatting, presets
  reminders.ts  local notifications (Android) / Notification API (web)
  sync.ts       sync (Google Drive app folder, or GitHub Gist), conflict copies, daily snapshots
  drive.ts      Google Drive app-folder client (token from the native GoogleAuth plugin)
  gemini.ts     Gemini REST streaming + tool declarations + notes → prompt; transcribe + ramble
  cal.ts        calendar sources (iCal via lazy-loaded ical.js, Notion), cache, entries per day
  voice.ts      microphone → 16 kHz WAV for Ramble
  actions.ts    AI tool calls → store edits (+ undo)
  ota.ts        self-hosted OTA (Capgo updater, manual mode)
  views/        Home, Calendar, Ramble, Notes, Editor, AI, Settings (+ CalendarSettings), DuePicker
desktop/src/    native Windows app: model, time, sync, ai, actions (AI edits), app (UI), main (fonts/theme/icon),
                cal (iCal parser + RRULE expansion, Notion), calview (Calendar view + settings),
                wall (wallpaper renderer + background mode)
```
