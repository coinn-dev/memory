import { useEffect, useState } from 'preact/hooks';
import { applyNow, installApk, lastUpdate, onUpdate, type Update } from '../ota';
import { toast } from '../toast';

/** A quiet bar when an update is waiting: a new app to install, or a restart to finish one. */
export function UpdateBar() {
  const [u, setU] = useState<Update>(lastUpdate());
  const [hidden, setHidden] = useState('');
  useEffect(() => onUpdate(setU), []);
  if (u.state !== 'apk' && u.state !== 'ready' && u.state !== 'zip') return null;
  if (hidden === u.version) return null;
  if (u.state === 'zip')
    return (
      <div class="update-bar" role="status">
        <span>Memory {u.version} is out. Download it, unzip it over your Memory folder, then press Reload on chrome://extensions.</span>
        <button onClick={() => window.open(u.zip, '_blank')}>Download</button>
        <button class="x" aria-label="Later" onClick={() => setHidden(u.version)}>
          ×
        </button>
      </div>
    );
  return (
    <div class="update-bar" role="status">
      <span>{u.state === 'apk' ? `Memory ${u.version} is ready to install.` : `Memory ${u.version} is ready.`}</span>
      <button onClick={async () => (u.state === 'apk' ? (await installApk(u.apk).then((m) => m && toast(m))) : applyNow(u.id))}>{u.state === 'apk' ? 'Install' : 'Restart'}</button>
      <button class="x" aria-label="Later" onClick={() => setHidden(u.version)}>
        ×
      </button>
    </div>
  );
}
