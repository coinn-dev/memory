import { useEffect, useState } from 'preact/hooks';

const parse = () => location.hash.replace(/^#\/?/, '').split('/').filter(Boolean);

export function useRoute(): string[] {
  const [r, set] = useState(parse);
  useEffect(() => {
    const f = () => set(parse());
    addEventListener('hashchange', f);
    return () => removeEventListener('hashchange', f);
  }, []);
  return r;
}

export const go = (path: string) => (location.hash = '/' + path.replace(/^\//, ''));
