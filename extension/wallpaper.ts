/*
 * The Chromebook wallpaper: Memory's desk card (today's page, the month, what's coming up) drawn on a
 * canvas by the extension's background worker, in the chosen calendar style. Calendars other than the
 * Gregorian one come from the browser's own Intl (Hijri Umm al-Qura, Hebrew, Indian national, Buddhist).
 */

export interface WallEntry {
  t: string; // title
  s: number; // start
  e: number; // end
  ad?: boolean; // all day
  sl?: string; // slot: morning / afternoon / evening
  c?: string; // note colour
  h?: string; // calendar highlight
  ck?: boolean;
}

export interface Wall {
  on: boolean;
  style: string;
  weekStart: number;
  marks: Record<string, string[]>;
  entries: WallEntry[];
  W: number;
  H: number;
  dpr: number;
  dark: boolean;
  at: number;
  /** Set when the wallpaper is switched on, so it's applied again. */
  set?: number;
  /** The screen to fit (its display id), or all of them. */
  screen?: string;
}

type Ctx = OffscreenCanvasRenderingContext2D;

const LIGHT = { paper: '#F3ECE0', sheet: '#FAF6EE', ink: '#26211C', mute: '#8C8276', line: '#DDD2C2', red: '#C0342A', onBand: '#FBF3EA' };
const DARK = { paper: '#1E1B18', sheet: '#25211D', ink: '#ECE4D8', mute: '#8F857A', line: '#3A342D', red: '#C8463A', onBand: '#FBF3EA' };
const NOTE: Record<string, [string, string]> = {
  ink: ['#26211C', '#ECE4D8'],
  red: ['#C0342A', '#C8463A'],
  indigo: ['#33558C', '#84A2D8'],
  gold: ['#B8860B', '#E0B443'],
  green: ['#3D7D4D', '#7DBB8A'],
  teal: ['#22808C', '#6CC0C9'],
  plum: ['#7D4277', '#C68BBF'],
};
const HL: Record<string, string> = { sky: '#7AA3D4', sage: '#8FB07F', rose: '#D68A96', sand: '#C8A865', lilac: '#A08CC9', mint: '#6FB8A6', peach: '#E0A07A' };

const KANJI = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九', '十'];
const kanji = (n: number) => (n <= 10 ? KANJI[n] : n < 20 ? '十' + KANJI[n - 10] : KANJI[Math.floor(n / 10)] + '十' + (n % 10 ? KANJI[n % 10] : ''));
const JA_DAYS = ['日曜日', '月曜日', '火曜日', '水曜日', '木曜日', '金曜日', '土曜日'];

const fmt = (loc: string, o: Intl.DateTimeFormatOptions, d: Date) => {
  try {
    return new Intl.DateTimeFormat(loc, o).format(d);
  } catch {
    return '';
  }
};
const partOf = (loc: string, o: Intl.DateTimeFormatOptions, d: Date, type: string) => {
  try {
    return new Intl.DateTimeFormat(loc, o).formatToParts(d).find((p) => p.type === type)?.value ?? '';
  } catch {
    return '';
  }
};

/* ---------- Christian year ---------- */

function easter(y: number) {
  const a = y % 19, b = Math.floor(y / 100), c = y % 100, d = Math.floor(b / 4), e = b % 4, f = Math.floor((b + 8) / 25), g = Math.floor((b - f + 1) / 3);
  const h = (19 * a + b - d - g + 15) % 30, i = Math.floor(c / 4), k = c % 4, l = (32 + 2 * e + 2 * i - h - k) % 7, m = Math.floor((a + 11 * h + 22 * l) / 451);
  const month = Math.floor((h + l - 7 * m + 114) / 31), day = ((h + l - 7 * m + 114) % 31) + 1;
  return new Date(y, month - 1, day);
}
const addDays = (d: Date, n: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
function season(d: Date): [string, string] {
  const y = d.getFullYear();
  const xmas = new Date(y, 11, 25);
  const advent = addDays(xmas, -((xmas.getDay() || 7) + 21)); // fourth Sunday before Christmas
  const ea = easter(y);
  if (d >= xmas || d < new Date(y, 0, 6)) return ['Christmas', '#B8922A'];
  if (d >= advent) return ['Advent', '#5B3A8C'];
  if (d >= addDays(ea, -46) && d < ea) return ['Lent', '#5B3A8C'];
  if (d >= ea && d < addDays(ea, 49)) return ['Easter', '#B8922A'];
  if (+d === +addDays(ea, 49)) return ['Pentecost', '#B0342A'];
  return ['Ordinary Time', '#3D7D4D'];
}

/** What the band and the page say for this style. */
function look(style: string, d: Date, dark: boolean) {
  const en = (o: Intl.DateTimeFormatOptions) => fmt('en-GB', o, d);
  const base = { band: dark ? '#C8463A' : '#C0342A', title: en({ month: 'long' }), sub: '', right: String(d.getFullYear()), rightSub: '', week: en({ weekday: 'long' }), line: '', red: true };
  switch (style) {
    case 'east': {
      const reiwa = d.getFullYear() - 2018;
      return { ...base, title: kanji(d.getMonth() + 1) + '月', sub: en({ month: 'long' }), right: `令和${kanji(reiwa)}年`, week: `${JA_DAYS[d.getDay()]}  ·  ${en({ weekday: 'long' })}` };
    }
    case 'simple':
      return { ...base, band: dark ? '#3A342D' : '#2E2A26', red: false };
    case 'christian': {
      const [name, colour] = season(d);
      return { ...base, band: colour, right: name, rightSub: String(d.getFullYear()), red: false, line: name === 'Christmas' && d.getMonth() === 11 && d.getDate() === 25 ? 'Christmas Day' : '' };
    }
    case 'islamic': {
      const ar = partOf('ar-SA-u-ca-islamic-umalqura', { month: 'long', year: 'numeric', day: 'numeric' }, d, 'month');
      const y = partOf('en-u-ca-islamic-umalqura', { year: 'numeric' }, d, 'year');
      return { ...base, band: '#1E5B46', title: ar || en({ month: 'long' }), sub: en({ month: 'long' }), right: `${y} AH`, red: false, line: fmt('en-u-ca-islamic-umalqura', { day: 'numeric', month: 'long', year: 'numeric' }, d) };
    }
    case 'hebrew': {
      const he = partOf('he-u-ca-hebrew', { month: 'long', day: 'numeric' }, d, 'month');
      const y = partOf('en-u-ca-hebrew', { year: 'numeric' }, d, 'year');
      return { ...base, band: '#23406E', title: he || en({ month: 'long' }), sub: en({ month: 'long' }), right: y, red: false, line: fmt('en-u-ca-hebrew', { day: 'numeric', month: 'long', year: 'numeric' }, d) };
    }
    case 'hindu': {
      const hi = partOf('hi-IN-u-ca-indian', { month: 'long', day: 'numeric' }, d, 'month');
      const y = partOf('en-u-ca-indian', { year: 'numeric' }, d, 'year');
      return { ...base, band: '#B8561D', title: hi || en({ month: 'long' }), sub: en({ month: 'long' }), right: `Saka ${y}`, red: false, line: fmt('en-u-ca-indian', { day: 'numeric', month: 'long', year: 'numeric' }, d) };
    }
    case 'buddhist': {
      const y = partOf('en-u-ca-buddhist', { year: 'numeric' }, d, 'year');
      return { ...base, band: '#7B2D26', right: `BE ${y}`, red: false };
    }
    default:
      return base;
  }
}

const ymd = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
const dayStart = (t: number) => new Date(t).setHours(0, 0, 0, 0);

function round(g: Ctx, x: number, y: number, w: number, h: number, r: number) {
  g.beginPath();
  g.roundRect(x, y, w, h, r);
}

function fit(g: Ctx, s: string, max: number) {
  if (g.measureText(s).width <= max) return s;
  while (s.length > 1 && g.measureText(s + '…').width > max) s = s.slice(0, -1);
  return s + '…';
}

function label(e: WallEntry, today: number) {
  const day = dayStart(e.s);
  let t = e.ad ? '' : e.sl ? e.sl[0].toUpperCase() + e.sl.slice(1) : new Date(e.s).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }).replace(':00', '');
  if (day <= today) return t || 'Today';
  if (day === dayStart(today + 864e5 * 1.5)) return t ? 'Tmrw ' + t : 'Tomorrow';
  const date = new Date(e.s).toLocaleDateString([], { weekday: 'short', day: 'numeric' });
  return t ? `${date} ${t}` : date;
}

/** Things still to come, soonest first (today's all-day ones included). */
export function upcoming(w: Wall, now: number): WallEntry[] {
  const today = dayStart(now);
  return w.entries
    .filter((e) => (e.ad ? Math.max(e.e, e.s + 1) > today : Math.max(e.e, e.s) >= now))
    .sort((a, b) => a.s - b.s)
    .slice(0, 8);
}

/**
 * `safe`: the part of the picture every screen shows. ChromeOS fills each screen with the same picture,
 * cropping its sides or top on screens of another shape, so the card stays inside the part they share.
 */
export function drawWallpaper(w: Wall, now: number, safe?: { x: number; y: number; w: number; h: number }): OffscreenCanvas {
  const W = Math.max(640, w.W), H = Math.max(400, w.H);
  const S = safe ?? { x: 0, y: 0, w: W, h: H };
  const cv = new OffscreenCanvas(W, H);
  const g = cv.getContext('2d')!;
  const k = w.dark ? DARK : LIGHT;
  const d = new Date(now);
  const L = look(w.style, d, w.dark);
  g.fillStyle = k.paper;
  g.fillRect(0, 0, W, H);

  const next = upcoming(w, now);
  let dp = Math.max(1, Math.min(w.dpr || 1, S.h / 560));
  const margin = 32 * dp;
  let cw = Math.min(340 * dp, S.w * (S.w > S.h ? 0.3 : 0.84));
  let dayH = cw * 0.92, monthH = cw * 0.86, row = 30 * dp;
  let listH = 44 * dp + Math.max(1, next.length) * row;
  const gap = 14 * dp;
  const avail = S.h - 2 * margin - 48 * dp; // the shelf
  const total = dayH + monthH + listH + 2 * gap;
  if (total > avail) {
    const f = avail / total;
    cw *= f;
    dayH *= f;
    monthH *= f;
    row *= f;
    listH *= f;
    dp *= f;
  }
  const x = S.w > S.h ? S.x + S.w - margin - cw : S.x + (S.w - cw) / 2;
  let y = S.y + margin;
  const r = 14 * dp;
  const card = (h: number) => {
    g.fillStyle = 'rgba(0,0,0,0.13)';
    round(g, x + dp, y + 2 * dp, cw, h, r);
    g.fill();
    g.fillStyle = k.sheet;
    round(g, x, y, cw, h, r);
    g.fill();
  };

  /* today's page */
  card(dayH);
  g.save();
  round(g, x, y, cw, dayH, r);
  g.clip();
  const bandH = dayH * 0.2;
  g.fillStyle = L.band;
  g.fillRect(x, y, cw, bandH);
  g.fillStyle = k.onBand;
  g.textBaseline = 'alphabetic';
  g.font = `600 ${bandH * 0.38}px serif`;
  g.textAlign = 'left';
  g.fillText(fit(g, L.title, cw * 0.55), x + 14 * dp, y + bandH * 0.55);
  g.font = `${bandH * 0.17}px sans-serif`;
  if (L.sub) g.fillText(L.sub, x + 14 * dp, y + bandH * 0.82);
  g.textAlign = 'right';
  g.font = `600 ${bandH * 0.2}px sans-serif`;
  g.fillText(fit(g, L.right, cw * 0.4), x + cw - 14 * dp, y + bandH * 0.45);
  g.font = `${bandH * 0.16}px sans-serif`;
  if (L.rightSub) g.fillText(L.rightSub, x + cw - 14 * dp, y + bandH * 0.75);
  g.restore();

  g.textAlign = 'center';
  g.fillStyle = L.red ? k.red : k.ink;
  g.font = `700 ${dayH * 0.36}px serif`;
  const cx = x + cw / 2;
  g.fillText(String(d.getDate()), cx, y + bandH + dayH * 0.42);
  g.fillStyle = k.ink;
  g.font = `${dayH * 0.06}px sans-serif`;
  g.fillText(L.week, cx, y + bandH + dayH * 0.53);
  g.fillStyle = k.mute;
  g.font = `${dayH * 0.045}px sans-serif`;
  g.fillText(d.toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }), cx, y + bandH + dayH * 0.61);
  if (L.line) {
    g.strokeStyle = k.line;
    g.lineWidth = Math.max(1, 0.7 * dp);
    g.beginPath();
    g.moveTo(x + 14 * dp, y + dayH * 0.86);
    g.lineTo(x + cw - 14 * dp, y + dayH * 0.86);
    g.stroke();
    g.fillStyle = k.ink;
    g.font = `${dayH * 0.05}px sans-serif`;
    g.fillText(fit(g, L.line, cw - 28 * dp), cx, y + dayH * 0.94);
  }
  y += dayH + gap;

  /* the month */
  card(monthH);
  const pad = 12 * dp;
  g.textAlign = 'left';
  g.fillStyle = k.ink;
  g.font = `600 ${monthH * 0.075}px serif`;
  g.fillText(w.style === 'east' ? L.title : d.toLocaleDateString('en-GB', { month: 'long' }), x + pad, y + monthH * 0.11);
  g.fillStyle = k.mute;
  g.font = `${monthH * 0.04}px sans-serif`;
  g.textAlign = 'right';
  g.fillText(d.toLocaleDateString('en-GB', { month: 'long', year: 'numeric' }), x + cw - pad, y + monthH * 0.11);
  const first = new Date(d.getFullYear(), d.getMonth(), 1);
  const lead = (first.getDay() - w.weekStart + 7) % 7;
  const days = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
  const rows = Math.ceil((lead + days) / 7);
  const gx = x + pad, gw = cw - 2 * pad, cellW = gw / 7;
  const top = y + monthH * 0.2, cellH = (monthH * 0.78) / (rows + 0.6);
  g.textAlign = 'center';
  g.font = `${cellH * 0.3}px sans-serif`;
  for (let i = 0; i < 7; i++) {
    const wd = (i + w.weekStart) % 7;
    g.fillStyle = wd === 0 ? k.red : wd === 6 ? NOTE.indigo[w.dark ? 1 : 0] : k.mute;
    g.fillText(new Date(2024, 0, 7 + wd).toLocaleDateString('en-GB', { weekday: 'narrow' }), gx + cellW * (i + 0.5), top + cellH * 0.35);
  }
  for (let n = 1; n <= days; n++) {
    const i = lead + n - 1, col = i % 7, rw = Math.floor(i / 7);
    const cxm = gx + cellW * (col + 0.5), cym = top + cellH * (rw + 0.6);
    const date = new Date(d.getFullYear(), d.getMonth(), n);
    const isToday = n === d.getDate();
    if (isToday) {
      g.fillStyle = L.band;
      round(g, cxm - cellW * 0.42, cym, cellW * 0.84, cellH * 0.9, 5 * dp);
      g.fill();
    }
    const wd = date.getDay();
    g.fillStyle = isToday ? k.onBand : wd === 0 ? k.red : wd === 6 ? NOTE.indigo[w.dark ? 1 : 0] : k.ink;
    g.font = `${isToday ? 700 : 500} ${cellH * 0.38}px serif`;
    g.fillText(String(n), cxm, cym + cellH * 0.48);
    const marks = w.marks[ymd(date)] ?? [];
    marks.forEach((m, j) => {
      const [t, v] = m.split(':');
      g.fillStyle = isToday ? k.onBand : t === 'c' ? (NOTE[v] ?? NOTE.ink)[w.dark ? 1 : 0] : HL[v] ?? HL.sky;
      g.beginPath();
      g.arc(cxm + (j - (marks.length - 1) / 2) * 5 * dp, cym + cellH * 0.72, 1.6 * dp, 0, Math.PI * 2);
      g.fill();
    });
  }
  y += monthH + gap;

  /* coming up */
  card(listH);
  g.textAlign = 'left';
  g.fillStyle = k.mute;
  g.font = `600 ${12.5 * dp}px sans-serif`;
  g.fillText('Coming up', x + 16 * dp, y + 26 * dp);
  g.strokeStyle = k.line;
  g.lineWidth = Math.max(1, 0.7 * dp);
  g.beginPath();
  g.moveTo(x + 16 * dp, y + 36 * dp);
  g.lineTo(x + cw - 16 * dp, y + 36 * dp);
  g.stroke();
  let ty = y + 36 * dp + row * 0.72;
  const today = dayStart(now);
  if (!next.length) {
    g.font = `${12 * dp}px sans-serif`;
    g.fillText('Nothing planned', x + 16 * dp, ty);
  }
  const whenW = 86 * dp;
  for (const e of next) {
    g.fillStyle = e.c ? (NOTE[e.c] ?? NOTE.ink)[w.dark ? 1 : 0] : HL[e.h ?? 'sky'] ?? k.mute;
    g.beginPath();
    g.arc(x + 20 * dp, ty - 4.5 * dp, 3.5 * dp, 0, Math.PI * 2);
    g.fill();
    g.fillStyle = k.mute;
    g.font = `${12 * dp}px sans-serif`;
    g.fillText(fit(g, label(e, today), whenW - 6 * dp), x + 32 * dp, ty);
    g.fillStyle = k.ink;
    g.font = `${13.5 * dp}px sans-serif`;
    g.fillText(fit(g, e.t || '', cw - 32 * dp - whenW - 16 * dp), x + 32 * dp + whenW, ty);
    ty += row;
  }
  return cv;
}

/**
 * The screens: the picture is made for the biggest one, and the card goes where every screen shows it.
 * ChromeOS shows one wallpaper on all screens (laptop and external monitors), filling each one.
 */
async function screens(c: any, wall: Wall) {
  try {
    const ds: any[] = await c.system.display.getInfo();
    const on = ds.filter((d: any) => d.isEnabled !== false);
    if (on.length) {
      // real pixels from the screen's current mode (bounds are in scaled units)
      const px = on.filter((d: any) => !wall.screen || d.id === wall.screen || !on.some((x: any) => x.id === wall.screen)).map((d: any) => {
        const m = d.modes?.find((x: any) => x.isSelected);
        const w = m?.widthInNativePixels || Math.round(d.bounds.width * (m?.deviceScaleFactor || 1));
        const h = m?.heightInNativePixels || Math.round(d.bounds.height * (m?.deviceScaleFactor || 1));
        const rotated = d.rotation === 90 || d.rotation === 270;
        return { w: rotated ? h : w, h: rotated ? w : h, s: Math.max(1, w / Math.max(1, d.bounds.width)) };
      });
      const big = px.reduce((a, b) => (b.w * b.h > a.w * a.h ? b : a));
      // the narrowest and the flattest shapes decide what's cropped away
      const minAspect = Math.min(...px.map((p) => p.w / p.h));
      const maxAspect = Math.max(...px.map((p) => p.w / p.h));
      const W = big.w, H = big.h, a = W / H;
      let safe = { x: 0, y: 0, w: W, h: H };
      if (minAspect < a) safe = { ...safe, w: Math.round(H * minAspect), x: Math.round((W - H * minAspect) / 2) };
      if (maxAspect > a) safe = { ...safe, h: Math.round(W / maxAspect), y: Math.round((H - W / maxAspect) / 2) };
      return { W, H, dpr: big.s, safe, count: on.length };
    }
  } catch {
    /* not on ChromeOS */
  }
  return { W: wall.W, H: wall.H, dpr: wall.dpr, safe: undefined, count: 1 };
}

/** Draws the wallpaper and hands it to ChromeOS (`c` is the chrome object of the worker or the window). */
export async function applyWallpaper(c: any, force = false) {
  const store = c.storage.local;
  const { wall, wallKey } = (await store.get(['wall', 'wallKey'])) as { wall?: Wall; wallKey?: string };
  if (!wall?.on) return;
  const now = Date.now();
  const sc = await screens(c, wall);
  const key = [new Date(now).toDateString(), JSON.stringify(wall.entries), JSON.stringify(wall.marks), wall.style, wall.weekStart, sc.W, sc.H, JSON.stringify(sc.safe), wall.dark, wall.set].join('|');
  if (!force && key === wallKey) return;
  try {
    const cv = drawWallpaper({ ...wall, W: sc.W, H: sc.H, dpr: sc.dpr }, now, sc.safe);
    const blob = await cv.convertToBlob({ type: 'image/png' });
    await c.wallpaper.setWallpaper({ data: await blob.arrayBuffer(), layout: 'CENTER_CROPPED', filename: 'memory-wallpaper.png' });
    await store.set({ wallKey: key, wallStatus: { ok: true, at: now, screens: sc.count, size: `${sc.W}×${sc.H}` } });
  } catch (e) {
    await store.set({ wallStatus: { ok: false, at: now, err: String((e as Error)?.message ?? e) } });
  }
}
