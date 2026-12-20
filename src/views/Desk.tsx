import { useEffect, useRef } from 'preact/hooks';
import { subscribe } from '../store';
import { subscribeCal } from '../cal';
import { subscribeSettings } from '../settings';
import { deskData } from '../widget';

/*
 * Desk view: the desk card (today's page, the month, what's coming up) full screen and always current,
 * like the PC's desktop card. On a Chromebook it opens in a window of its own, to keep on its own desk.
 */
export function Desk() {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let raf = 0;
    const draw = async () => {
      const cv = ref.current;
      if (!cv) return;
      const dpr = devicePixelRatio || 1;
      const W = Math.round(innerWidth * dpr), H = Math.round(innerHeight * dpr);
      const { drawWallpaper } = await import('../../extension/wallpaper');
      // the card in the middle of the screen
      const w = Math.min(W, Math.round(H * 0.8));
      const pic = drawWallpaper(deskData(W, H), Date.now(), { x: Math.round((W - w) / 2), y: 0, w, h: H });
      cv.width = W;
      cv.height = H;
      cv.getContext('2d')!.drawImage(pic, 0, 0);
    };
    const soon = () => (cancelAnimationFrame(raf), (raf = requestAnimationFrame(() => void draw())));
    soon();
    const offs = [subscribe(soon), subscribeCal(soon), subscribeSettings(soon)];
    addEventListener('resize', soon);
    const tick = setInterval(soon, 60e3); // the day turns over, "coming up" moves on
    return () => {
      offs.forEach((f: any) => typeof f === 'function' && f());
      removeEventListener('resize', soon);
      clearInterval(tick);
    };
  }, []);
  return <canvas ref={ref} class="desk-view" role="img" aria-label="Today, this month and what's coming up" onDblClick={() => (location.hash = '/home')} />;
}
