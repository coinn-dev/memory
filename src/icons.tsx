const P = {
  home: 'M4 11l8-7 8 7v9h-5v-6H9v6H4z',
  notes: 'M5 6h14M5 12h14M5 18h9',
  ai: 'M12 3l2 6 6 2-6 2-2 6-2-6-6-2 6-2z',
  settings: 'M4 7h10M18 7h2M4 17h4M12 17h8M14 4v6M8 14v6',
  plus: 'M12 5v14M5 12h14',
  back: 'M15 5l-7 7 7 7',
  clock: 'M12 7v5l3 2M12 3a9 9 0 100 18 9 9 0 000-18z',
  pin: 'M9 4h6l-1 5 4 4H6l4-4zM12 13v7',
  trash: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',
  send: 'M5 12h14M13 6l6 6-6 6',
  stop: 'M7 7h10v10H7z',
  x: 'M6 6l12 12M18 6L6 18',
  search: 'M11 4a7 7 0 100 14 7 7 0 000-14zM20 20l-4-4',
  next: 'M9 5l7 7-7 7',
  cal: 'M5 6.5h14V19H5zM5 10.5h14M9 4v4M15 4v4',
  up: 'M12 19V5M6 11l6-6 6 6',
  compose: 'M12 5H6a1 1 0 00-1 1v12a1 1 0 001 1h12a1 1 0 001-1v-6M16 4l4 4-8 8H8v-4z',
  check: 'M5 12.5l4.5 4.5L19 7.5',
  down: 'M6 9l6 6 6-6',
  copy: 'M9 9h10v10H9zM5 15V5h10',
  mic: 'M12 4a3 3 0 00-3 3v5a3 3 0 006 0V7a3 3 0 00-3-3zM6 11.5a6 6 0 0012 0M12 17.5V20',
};

export type IconName = keyof typeof P;

export const Icon = ({ n, s = 20 }: { n: IconName; s?: number }) => (
  <svg width={s} height={s} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d={P[n]} />
  </svg>
);
