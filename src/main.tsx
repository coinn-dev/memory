import { render } from 'preact';
import { App } from './App';
import { applyTheme } from './settings';
import { native } from './native';
import { ready } from './store';
import { startReminders } from './reminders';
import { startSync } from './sync';
import { otaStable, startOta } from './ota';
import { startCalendars } from './cal';
import { startWidget } from './widget';
import { diagStart, mark } from './diag';
import './styles.css';

applyTheme();
const safe = diagStart();
render(<App />, document.getElementById('app')!);
mark('drew the first screen');

ready.then(async () => {
  mark('notes loaded');
  if (await safe) {
    // The last starts crashed: keep the app usable and say so.
    const b = document.createElement('div');
    b.className = 'safe-banner';
    b.textContent = 'Safe mode: sync, calendars and the widget are paused after a crash. They come back next time Memory opens.';
    document.body.appendChild(b);
    mark('safe mode on');
    setTimeout(() => mark('ready'), 8000);
    return;
  }
  startSync();
  mark('sync started');
  startReminders();
  mark('reminders started');
  startCalendars();
  mark('calendars started');
  startWidget();
  mark('widget started');
  import('./chrome').then(({ startExt }) => startExt());
  startOta(); // tells the updater this version starts fine (skipped in safe mode, so a bad version rolls back)
  setTimeout(() => (mark('ready'), otaStable()), 15000); // ran fine for a while: a good start
});

// Web: #/pair/MEM1-… links pair this browser.
if (location.hash.startsWith('#/pair/')) import('./pair').then(({ applyPair }) => (applyPair(location.hash.slice(7)), (location.hash = '/settings')));

if (native) {
  // Android back button walks the hash history, exits at the root.
  import('@capacitor/app').then(async ({ App: CapApp }) => {
    CapApp.addListener('backButton', ({ canGoBack }) => (canGoBack ? history.back() : CapApp.exitApp()));
    // memory:// links: the PC's pairing QR code and the home-screen widget.
    const { openLink } = await import('./pair');
    CapApp.addListener('appUrlOpen', ({ url }) => ready.then(() => openLink(url)));
    const launch = await CapApp.getLaunchUrl();
    if (launch?.url) ready.then(() => openLink(launch.url));
  });
} else if (import.meta.env.PROD && 'serviceWorker' in navigator && location.protocol !== 'chrome-extension:') {
  navigator.serviceWorker.register('./sw.js');
}
