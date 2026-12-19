import { useEffect, useState } from 'preact/hooks';
import { applyNow, lastUpdate, onUpdate, type Update } from '../ota';

/** A quiet bar when an update is waiting: a new app to install, or a restart to finish one. */
export function UpdateBar() {
  const [u, setU] = useState<Update>(lastUpdate());
  const [hidden, setHidden] = useState('');
  useEffect(() => onUpdate(setU), []);
  if (u.state !== 'apk' && u.state !== 'ready') return null;
  if (hidden === u.version) return null;
  return (
    <div class="update-bar" role="status">
      <span>{u.state === 'apk' ? `Memory ${u.version} is ready to install.` : `Memory ${u.version} is ready.`}</span>
      <button onClick={() => (u.state === 'apk' ? (location.href = u.apk) : applyNow(u.id))}>{u.state === 'apk' ? 'Install' : 'Restart'}</button>
      <button class="x" aria-label="Later" onClick={() => setHidden(u.version)}>
        ×
      </button>
    </div>
  );
}
