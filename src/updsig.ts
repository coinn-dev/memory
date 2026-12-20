/*
 * Signed updates. Each release's update file is signed on the PC that makes releases (the key never
 * leaves it, and isn't on GitHub). Memory installs an update only when the signature matches the key
 * below, so even someone who broke into the GitHub account couldn't push a fake update.
 */

const KEY = '/zVYluxSpxeUAiz+bZxSE9oFAxfJDcPUYvV9Qeqt9NY=';
const bytes = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

/** The update file's contents, if it was signed by the release key; otherwise an error. */
export async function verifiedManifest(m: any): Promise<any> {
  if (typeof m?.signed !== 'string' || typeof m?.sig !== 'string') throw new Error('This update isn\u2019t signed, so it was skipped');
  const msg = new TextEncoder().encode(m.signed);
  let ok: boolean;
  try {
    const key = await crypto.subtle.importKey('raw', bytes(KEY), { name: 'Ed25519' }, false, ['verify']);
    ok = await crypto.subtle.verify({ name: 'Ed25519' }, key, bytes(m.sig), msg);
  } catch {
    // an older browser engine without Ed25519: check it in JavaScript instead
    ok = await (await import('./ed25519')).ed25519Verify(bytes(KEY), bytes(m.sig), msg);
  }
  if (!ok) throw new Error('This update\u2019s signature is wrong, so it was not installed');
  return JSON.parse(m.signed);
}
