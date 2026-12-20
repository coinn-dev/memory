//! The desktop: a traditional Japanese / Hong Kong style calendar.
//!
//! Washi paper, sumi ink, vermilion. In the middle, a tear-off day page (日めくり / 通勝 style):
//! a huge date, the weekday in Japanese and Chinese, the lunar date (農曆) and solar terms (節氣).
//! On the left, the week's plans (予定). On the right, the month card, with Sundays in red and
//! Saturdays in indigo, each day's lunar date and dots for what's on.
//!
//! The same drawing code paints the wallpaper image and the interactive month card that sits on
//! the desktop layer (above the wallpaper, below every window), so the two line up exactly.
#![cfg_attr(not(windows), allow(dead_code))] // the live card only runs on Windows

use crate::cal::{add_days, bucket, day_start, grid_days, CalStore, Entry, DAY};
use crate::model::Note;
use crate::time::local;
use crate::wall::{fit, measure, text, Canvas, Fonts, Rgb};
use ab_glyph::{Font, FontVec};
use chrono::{Datelike, NaiveDate};

/* ---------------- colours ---------------- */

#[derive(Clone, Copy)]
pub struct Ink {
    pub paper: Rgb,
    pub sheet: Rgb,
    pub ink: Rgb,
    pub mute: Rgb,
    pub faint: Rgb,
    pub line: Rgb,
    pub red: Rgb,
    pub blue: Rgb,
    pub on_red: Rgb,
    pub wash: Rgb,
}

pub fn ink(dark: bool) -> Ink {
    if dark {
        Ink {
            paper: Rgb(22, 20, 17),
            sheet: Rgb(30, 27, 23),
            ink: Rgb(236, 229, 214),
            mute: Rgb(150, 140, 124),
            faint: Rgb(84, 77, 67),
            line: Rgb(56, 51, 44),
            red: Rgb(214, 82, 62),
            blue: Rgb(126, 156, 196),
            on_red: Rgb(250, 240, 226),
            wash: Rgb(42, 38, 32),
        }
    } else {
        Ink {
            paper: Rgb(240, 233, 219),
            sheet: Rgb(251, 247, 238),
            ink: Rgb(33, 28, 24),
            mute: Rgb(128, 116, 101),
            faint: Rgb(190, 178, 160),
            line: Rgb(218, 207, 188),
            red: Rgb(192, 52, 40),
            blue: Rgb(46, 76, 120),
            on_red: Rgb(252, 244, 232),
            wash: Rgb(236, 226, 208),
        }
    }
}

/// A note's dot colour in ink on paper.
pub fn note_ink(k: &Ink, key: &str) -> Rgb {
    let dark = k.paper.0 < 100;
    match key {
        "red" => k.red,
        "indigo" => if dark { Rgb(132, 162, 216) } else { Rgb(51, 85, 140) },
        "gold" => if dark { Rgb(224, 180, 67) } else { Rgb(176, 128, 14) },
        "green" => if dark { Rgb(116, 192, 136) } else { Rgb(61, 125, 77) },
        "teal" => if dark { Rgb(92, 195, 205) } else { Rgb(34, 128, 140) },
        "plum" => if dark { Rgb(200, 137, 192) } else { Rgb(125, 66, 119) },
        _ => k.ink,
    }
}

/// A calendar's soft highlight on paper, and its stronger bar colour.
pub fn hl_ink(k: &Ink, key: &str) -> (Rgb, Rgb) {
    let dark = k.paper.0 < 100;
    let (soft, bar) = match key {
        "sage" => (Rgb(225, 235, 220), Rgb(143, 176, 127)),
        "rose" => (Rgb(246, 223, 226), Rgb(214, 138, 150)),
        "sand" => (Rgb(241, 231, 209), Rgb(200, 168, 101)),
        "lilac" => (Rgb(231, 224, 243), Rgb(160, 140, 201)),
        "mint" => (Rgb(216, 239, 233), Rgb(111, 184, 166)),
        "peach" => (Rgb(248, 227, 213), Rgb(224, 160, 122)),
        _ => (Rgb(221, 233, 246), Rgb(122, 163, 212)),
    };
    // on dark paper the wash is the bar colour, faintly
    if dark { (mix(k.sheet, bar, 0.16), bar) } else { (mix(soft, k.sheet, 0.25), bar) }
}

/// Time label for a list row: 終日 for all day, Morning / Afternoon / Evening for a rough time, else the time.
fn when_label(e: &crate::cal::Entry, day: i64) -> String {
    if e.all_day || e.start < day {
        return "終日".into();
    }
    match e.slot.as_deref() {
        Some("morning") => "Morning".into(),
        Some("afternoon") => "Afternoon".into(),
        Some("evening") => "Evening".into(),
        _ => hm(e.start),
    }
}

/// One list row's mark and title: a coloured dot for your notes; a soft highlight band and bar for
/// calendar events, with your notes on the event after the title.
#[allow(clippy::too_many_arguments)]
fn entry_line(cv: &mut Canvas, k: &Ink, f: &Fonts, s: f32, e: &crate::cal::Entry, mx: f32, y: f32, right: f32, size: f32, past: bool) {
    let tc = if past { k.faint } else { k.ink };
    if let Some(h) = &e.hl {
        let (soft, bar) = hl_ink(k, h);
        cv.round_rect(mx - 5.0 * s, y - size * 1.08, right - mx + 9.0 * s, size * 1.48, 4.0 * s, if past { mix(soft, k.sheet, 0.5) } else { soft });
        cv.rect(mx + 2.0 * s, y - size * 0.86, 2.4 * s, size * 0.9, if past { k.faint } else { bar });
    } else {
        cv.circle(mx + 3.0 * s, y - size * 0.34, 3.2 * s, if past { k.faint } else { note_ink(k, &e.color) });
    }
    let tx = mx + 16.0 * s;
    let title = fit(&f.regular, size, &e.title, right - tx);
    let tf = if title.chars().any(|ch| ch as u32 > 0x2E80) { f.serif(&title) } else { &f.regular };
    let w = put(cv, tf, size, tx, y, &title, tc, 0.0);
    if let Some((_, d)) = &e.detail {
        let room = right - tx - w - 12.0 * s;
        if room > 40.0 * s {
            let t = fit(&f.regular, size * 0.84, &format!("— {d}"), room);
            let df = if t.chars().any(|ch| ch as u32 > 0x2E80) { f.serif(&t) } else { &f.regular };
            put(cv, df, size * 0.84, tx + w + 12.0 * s, y, &t, k.mute, 0.0);
        }
    }
}

/* ---------------- calendar words ---------------- */

const KANJI: [&str; 11] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十"];
const WEEK_JA: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];
const WEEK_ZH: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];
const MONTH_JA: [&str; 12] = ["睦月", "如月", "弥生", "卯月", "皐月", "水無月", "文月", "葉月", "長月", "神無月", "霜月", "師走"];

/// 1..=99 in kanji: 8 → 八, 12 → 十二, 20 → 二十, 31 → 三十一.
pub fn kanji_num(n: u32) -> String {
    match n {
        0..=10 => KANJI[n as usize].to_string(),
        11..=19 => format!("十{}", KANJI[(n % 10) as usize]),
        _ => format!("{}十{}", KANJI[(n / 10) as usize], if n.is_multiple_of(10) { "" } else { KANJI[(n % 10) as usize] }),
    }
}

/// Japanese era year: 2026 → 令和八年.
pub fn reiwa(y: i32) -> String {
    match y - 2018 {
        1 => "令和元年".into(),
        n if n > 1 => format!("令和{}年", kanji_num(n as u32)),
        _ => String::new(),
    }
}

pub struct Lunar {
    /// 冬月, 臘月, 正月… (閏 for leap months)
    pub month: String,
    /// 初一 … 三十
    pub day: String,
    pub day_n: u8,
    /// 丙午 · 馬年
    pub year: String,
}

pub fn lunar(d: NaiveDate) -> Option<Lunar> {
    use chinese_lunisolar_calendar::{ChineseVariant, LunisolarDate};
    let l = LunisolarDate::from_date(d).ok()?;
    let m = l.to_lunar_month();
    let year = l.to_string().split('　').nth(1).unwrap_or("").replace('、', " · ");
    Some(Lunar { month: m.to_str(ChineseVariant::Traditional).to_string(), day: l.to_lunar_day().to_str().to_string(), day_n: l.to_lunar_day().to_u8(), year })
}

/// The 24 solar terms (節氣) by Gregorian month, with the 21st-century day constants.
const TERMS: [(&str, f64); 24] = [
    ("小寒", 5.4055),
    ("大寒", 20.12),
    ("立春", 3.87),
    ("雨水", 18.73),
    ("驚蟄", 5.63),
    ("春分", 20.646),
    ("清明", 4.81),
    ("穀雨", 20.1),
    ("立夏", 5.52),
    ("小滿", 21.04),
    ("芒種", 5.678),
    ("夏至", 21.37),
    ("小暑", 7.108),
    ("大暑", 22.83),
    ("立秋", 7.5),
    ("處暑", 23.13),
    ("白露", 7.646),
    ("秋分", 23.042),
    ("寒露", 8.318),
    ("霜降", 23.438),
    ("立冬", 7.438),
    ("小雪", 22.36),
    ("大雪", 7.18),
    ("冬至", 21.94),
];

/// The solar term that falls on `d`, if any (2000–2099).
pub fn solar_term(d: NaiveDate) -> Option<&'static str> {
    let y = d.year();
    if !(2000..2100).contains(&y) {
        return None;
    }
    let yy = (y % 100) as f64;
    let m = d.month() as usize;
    for k in 0..2 {
        let (name, c) = TERMS[(m - 1) * 2 + k];
        let leap = if m <= 2 { ((yy - 1.0) / 4.0).floor() } else { (yy / 4.0).floor() };
        let day = (yy * 0.2422 + c).floor() - leap;
        if day as u32 == d.day() {
            return Some(name);
        }
    }
    None
}

/// The next solar term on or after `d` within `days`.
pub fn next_term(d: NaiveDate, days: u32) -> Option<(NaiveDate, &'static str)> {
    (0..=days).filter_map(|i| d.checked_add_days(chrono::Days::new(i as u64))).find_map(|x| solar_term(x).map(|t| (x, t)))
}

/// Small label under a day number: the solar term, the lunar month on 初一, else the lunar day.
fn lunar_label(d: NaiveDate) -> (String, bool) {
    if let Some(t) = solar_term(d) {
        return (t.to_string(), true);
    }
    match lunar(d) {
        Some(l) if l.day_n == 1 => (l.month, false),
        Some(l) => (l.day, false),
        None => (String::new(), false),
    }
}

/* ---------------- fonts ---------------- */

/// The first CJK font that has every character of `s` (Windows ships different ones per region).
fn cjk<'a>(list: &'a [FontVec], fallback: &'a FontVec, s: &str) -> &'a FontVec {
    list.iter().find(|f| s.chars().filter(|c| !c.is_whitespace()).all(|c| f.glyph_id(c).0 != 0)).or(list.first()).unwrap_or(fallback)
}

impl Fonts {
    fn serif(&self, s: &str) -> &FontVec {
        cjk(&self.serif, &self.regular, s)
    }
    fn serif_bold(&self, s: &str) -> &FontVec {
        if self.serif_bold.is_empty() {
            return self.serif(s);
        }
        cjk(&self.serif_bold, &self.bold, s)
    }
}

/// The font for a string: Segoe UI for Arabic and Hebrew (shaped by `tradition::visual`), the serif otherwise.
fn tfont<'a>(f: &'a Fonts, s: &str, bold: bool) -> &'a FontVec {
    if crate::tradition::has_rtl(s) {
        if bold { &f.bold } else { &f.regular }
    } else if bold {
        f.serif_bold(s)
    } else {
        f.serif(s)
    }
}

/// `put` for any script: right-to-left text is joined and ordered for drawing first.
#[allow(clippy::too_many_arguments)]
fn tput(cv: &mut Canvas, f: &Fonts, bold: bool, size: f32, x: f32, y: f32, s: &str, c: Rgb, align: f32) -> f32 {
    let v = crate::tradition::visual(s);
    put(cv, tfont(f, s, bold), size, x, y, &v, c, align)
}

/// The band colour of a style (the original red for east).
fn band_at(style: &str, k: &Ink) -> Rgb {
    let now = crate::time::now_ms();
    crate::tradition::of(style, date_of(now), now, k.red).map(|t| t.band).unwrap_or(k.red)
}

/// Fills a convex polygon row by row (the canvas has rectangles and circles only).
fn fill_poly(cv: &mut Canvas, pts: &[(f32, f32)], c: Rgb) {
    let (y0, y1) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let mut y = y0.floor();
    while y < y1 {
        let yc = y + 0.5;
        let mut xs: Vec<f32> = vec![];
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            if (a.1 <= yc && b.1 > yc) || (b.1 <= yc && a.1 > yc) {
                xs.push(a.0 + (yc - a.1) / (b.1 - a.1) * (b.0 - a.0));
            }
        }
        if xs.len() >= 2 {
            let (l, r) = xs.iter().fold((f32::MAX, f32::MIN), |(l, r), x| (l.min(*x), r.max(*x)));
            cv.rect(l, y, r - l, 1.0, c);
        }
        y += 1.0;
    }
}

fn star8(cv: &mut Canvas, cx: f32, cy: f32, r: f32, c: Rgb) {
    let q = r * 0.72;
    fill_poly(cv, &[(cx - q, cy - q), (cx + q, cy - q), (cx + q, cy + q), (cx - q, cy + q)], c);
    fill_poly(cv, &[(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)], c);
}

/// Faint eight-pointed stars printed into the band (the Islamic style).
fn star_pattern(cv: &mut Canvas, b: R, size: f32, c: Rgb) {
    let old = cv.alpha;
    cv.alpha = old * 0.12;
    cv.clip = Some((b.x, b.y, b.w, b.h));
    let step = size * 1.6;
    let mut row = 0;
    let mut y = b.y + step / 2.0;
    while y < b.y + b.h + step {
        let mut x = b.x + if row % 2 == 0 { 0.0 } else { step / 2.0 };
        while x < b.x + b.w + step {
            star8(cv, x, y, size / 2.0, c);
            x += step;
        }
        y += step * 0.86;
        row += 1;
    }
    cv.clip = None;
    cv.alpha = old;
}

/// The seal in the corner of the day page, drawn plainly in the style's colour.
fn draw_seal(cv: &mut Canvas, kind: &str, x: f32, y: f32, sz: f32, c: Rgb, on: Rgb) {
    let (cx, cy) = (x + sz / 2.0, y + sz / 2.0);
    match kind {
        "cross" => {
            let w = sz * 0.16;
            cv.rect(cx - w / 2.0, y + sz * 0.08, w, sz * 0.84, c);
            cv.rect(x + sz * 0.24, y + sz * 0.3, sz * 0.52, w, c);
        }
        "star8" => {
            star8(cv, cx, cy, sz * 0.46, c);
            cv.circle(cx, cy, sz * 0.13, on);
        }
        "star6" => {
            let w = sz * 0.07;
            for k in 0..2 {
                let pts: Vec<(f32, f32)> = (0..3)
                    .map(|i| {
                        let a = std::f32::consts::PI * 2.0 / 3.0 * i as f32 + if k == 0 { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
                        (cx + a.cos() * sz * 0.44, cy + a.sin() * sz * 0.44)
                    })
                    .collect();
                for i in 0..3 {
                    let (a, b) = (pts[i], pts[(i + 1) % 3]);
                    cv.line(a.0, a.1, b.0, b.1, w, c);
                }
            }
        }
        "lotus" => {
            for i in 0..8 {
                let a = std::f32::consts::FRAC_PI_4 * i as f32;
                cv.circle(cx + a.cos() * sz * 0.3, cy + a.sin() * sz * 0.3, sz * 0.14, c);
            }
            cv.circle(cx, cy, sz * 0.17, on);
            cv.circle(cx, cy, sz * 0.09, c);
        }
        "wheel" => {
            let w = sz * 0.07;
            for i in 0..48 {
                let (a, b) = (std::f32::consts::PI * 2.0 * i as f32 / 48.0, std::f32::consts::PI * 2.0 * (i + 1) as f32 / 48.0);
                cv.line(cx + a.cos() * sz * 0.4, cy + a.sin() * sz * 0.4, cx + b.cos() * sz * 0.4, cy + b.sin() * sz * 0.4, w, c);
            }
            cv.circle(cx, cy, sz * 0.12, c);
            cv.circle(cx, cy, sz * 0.06, on);
            for i in 0..8 {
                let a = std::f32::consts::FRAC_PI_4 * i as f32;
                cv.line(cx + a.cos() * sz * 0.1, cy + a.sin() * sz * 0.1, cx + a.cos() * sz * 0.48, cy + a.sin() * sz * 0.48, w, c);
            }
        }
        _ => {}
    }
}

/// Text with horizontal alignment (0 = left, 0.5 = centre, 1 = right). Returns the width.
#[allow(clippy::too_many_arguments)]
fn put(cv: &mut Canvas, f: &FontVec, size: f32, x: f32, y: f32, s: &str, c: Rgb, align: f32) -> f32 {
    let w = measure(f, size, s);
    text(cv, f, size, x - w * align, y, s, c);
    w
}

/* ---------------- layout ---------------- */

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn grow(&self, d: f32) -> R {
        R { x: self.x - d, y: self.y - d, w: self.w + 2.0 * d, h: self.h + 2.0 * d }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub w: u32,
    pub h: u32,
    pub s: f32,
    pub agenda: R,
    /// The tabbed calendar: tab row + body.
    pub main: R,
    pub tabs: R,
    pub body: R,
}

impl Layout {
    pub fn new(w: u32, h: u32) -> Layout {
        let s = (h as f32 / 1080.0).min(w as f32 / 1920.0).max(0.45);
        let total = 1000.0 * s;
        let x0 = ((w as f32 - total) / 2.0).round();
        let ht = 740.0 * s;
        let y0 = ((h as f32 - ht) / 2.0 - 22.0 * s).round(); // a touch above centre: the taskbar
        let main = R { x: x0 + 440.0 * s, y: y0, w: 560.0 * s, h: ht };
        Layout {
            w,
            h,
            s,
            agenda: R { x: x0, y: y0 + 52.0 * s, w: 360.0 * s, h: ht - 52.0 * s },
            main,
            tabs: R { x: main.x, y: main.y, w: main.w, h: 46.0 * s },
            body: R { x: main.x, y: main.y + 46.0 * s, w: main.w, h: ht - 46.0 * s },
        }
    }

    /// The live card's window: the tabbed calendar plus a margin of paper.
    pub fn card_window(&self) -> R {
        let g = self.main.grow(18.0 * self.s);
        R { x: g.x.floor(), y: g.y.floor(), w: g.w.ceil(), h: g.h.ceil() }
    }

    /// The live calendar's whole window: the card, plus room for a torn page to fall away (down to the
    /// bottom of the screen, and out to the right). Only the card part shows except while a page falls.
    pub fn rip_window(&self) -> R {
        let c = self.card_window();
        let bottom = self.h as f32;
        let right = (self.w as f32).min(c.x + c.w + 440.0 * self.s); // the sheet swings out to the right
        let left = (c.x - 60.0 * self.s).max(self.agenda.x + self.agenda.w + 10.0 * self.s);
        R { x: left.floor(), y: c.y, w: (right - left).ceil(), h: (bottom - c.y).ceil() }
    }
}

/* ---------------- data ---------------- */

/// What the drawing needs: your notes and calendars.
pub struct Data<'a> {
    pub notes: &'a [&'a Note],
    pub cal: &'a mut CalStore,
}

impl Data<'_> {
    fn range(&mut self, from: i64, to: i64) -> Vec<Entry> {
        self.cal.entries(self.notes, from, to)
    }
}

fn hm(t: i64) -> String {
    local(t).format("%-I:%M %p").to_string()
}

fn date_of(t: i64) -> NaiveDate {
    local(t).date_naive()
}

/* ---------------- background ---------------- */

/// Washi paper: a soft fibre grain from each pixel's screen position (so separate canvases join
/// seamlessly), and a band of seigaiha waves along the bottom.
pub fn background(cv: &mut Canvas, lay: &Layout, k: &Ink) {
    let (cx0, cy0, cw, ch) = cv.screen_rect();
    for y in 0..ch {
        for x in 0..cw {
            let (sx, sy) = (cx0 + x as i32, cy0 + y as i32);
            let mut hsh = (sx as u32).wrapping_mul(0x9E37_79B1) ^ (sy as u32).wrapping_mul(0x85EB_CA77);
            hsh ^= hsh >> 15;
            hsh = hsh.wrapping_mul(0x2C1B_3C6D);
            hsh ^= hsh >> 12;
            let n = (hsh & 0xFF) as f32 / 255.0 - 0.5; // -0.5..0.5
            // occasional long fibres
            let fibre = ((sx as f32 * 0.013 + sy as f32 * 0.21).sin() * (sy as f32 * 0.05 + sx as f32 * 0.002).cos()).abs() > 0.995;
            let d = n * 3.0 + if fibre { -4.0 } else { 0.0 };
            let c = Rgb(clamp8(k.paper.0 as f32 + d), clamp8(k.paper.1 as f32 + d), clamp8(k.paper.2 as f32 + d * 0.9));
            cv.set(sx, sy, c);
        }
    }
    // 青海波 band
    let s = lay.s;
    let r = 46.0 * s;
    let top = lay.h as f32 - 190.0 * s;
    let wave = mix(k.paper, k.line, 0.55);
    let mut row = 0;
    let mut y = top;
    while y < lay.h as f32 + r {
        let off = if row % 2 == 0 { 0.0 } else { r };
        let mut x = -r * 2.0 + off;
        while x < lay.w as f32 + r * 2.0 {
            // fade in from the top of the band
            let a = ((y - top) / (140.0 * s)).clamp(0.15, 1.0) * 0.9;
            cv.alpha = a;
            cv.seigaiha(x, y, r, k.paper, wave, 1.3 * s);
            cv.alpha = 1.0;
            x += r * 2.0;
        }
        y += r * 0.5;
        row += 1;
    }
}

fn clamp8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| clamp8(x as f32 + (y as f32 - x as f32) * t);
    Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// A soft drop shadow: only the parts that show past the right and bottom edges of `r`.
fn drop_shadow(cv: &mut Canvas, r: R, steps: usize, step: f32, s: f32) {
    for i in 1..=steps {
        let d = i as f32 * step * s;
        cv.alpha = 0.035;
        let (x, y) = (r.x + d * 0.3, r.y + d);
        // right strip and bottom strip of the offset rectangle that stick out from under `r`
        let right = (x + r.w) - (r.x + r.w);
        if right > 0.0 {
            cv.rect(r.x + r.w, y, right, r.h, Rgb(0, 0, 0));
        }
        cv.rect(x, r.y + r.h, r.w - right.max(0.0), y + r.h - (r.y + r.h), Rgb(0, 0, 0));
        if right > 0.0 {
            cv.rect(r.x + r.w, r.y + r.h, right, y + r.h - (r.y + r.h), Rgb(0, 0, 0));
        }
    }
    cv.alpha = 1.0;
}

fn sheet(cv: &mut Canvas, r: R, k: &Ink, s: f32) {
    // soft shadow, then the paper sheet with a hairline edge
    drop_shadow(cv, r, 6, 1.6, s);
    cv.alpha = 1.0;
    cv.rect(r.x, r.y, r.w, r.h, k.sheet);
    let t = (1.0 * s).max(1.0);
    cv.rect(r.x, r.y, r.w, t, k.line);
    cv.rect(r.x, r.y + r.h - t, r.w, t, k.line);
    cv.rect(r.x, r.y, t, r.h, k.line);
    cv.rect(r.x + r.w - t, r.y, t, r.h, k.line);
}

fn weekday_color(k: &Ink, d: NaiveDate) -> Rgb {
    match d.weekday().num_days_from_sunday() {
        0 => k.red,
        6 => k.blue,
        _ => k.ink,
    }
}

/* ---------------- paper ---------------- */

fn hash2(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h
}

/// Smooth 1-D value noise in 0..1.
fn vnoise(x: f32, seed: u32) -> f32 {
    let i = x.floor();
    let t = x - i;
    let a = (hash2(i as i32, 0, seed) & 0xFFFF) as f32 / 65535.0;
    let b = (hash2(i as i32 + 1, 0, seed) & 0xFFFF) as f32 / 65535.0;
    a + (b - a) * (t * t * (3.0 - 2.0 * t))
}

/// Depth of the torn edge below the binding at x (page-relative), different for every day.
fn tear(x: f32, s: f32, seed: u32) -> f32 {
    let big = vnoise(x / (11.0 * s), seed);
    let small = vnoise(x / (2.6 * s), seed ^ 0x51);
    let notch = if hash2((x / (5.0 * s)) as i32, 7, seed).is_multiple_of(23) { 3.0 * s } else { 0.0 };
    3.0 * s + big * 6.0 * s + small * 2.2 * s + notch
}

fn day_seed(day: i64) -> u32 {
    (day / DAY) as u32 ^ 0x6D2B_79F5
}

/// Paper sheet with grain and fibres that belong to the sheet (they move with it when it tears).
fn paper(cv: &mut Canvas, r: R, base: Rgb, seed: u32) {
    let (cx0, cy0, cw, ch) = cv.screen_rect();
    let x0 = (r.x.floor() as i32).max(cx0);
    let y0 = (r.y.floor() as i32).max(cy0);
    let x1 = ((r.x + r.w).ceil() as i32).min(cx0 + cw as i32);
    let y1 = ((r.y + r.h).ceil() as i32).min(cy0 + ch as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            let (lx, ly) = (x - r.x as i32, y - r.y as i32);
            let h = hash2(lx, ly, seed);
            let n = (h & 0xFF) as f32 / 255.0 - 0.5;
            let fibre = hash2(lx / 9, ly / 2 + (lx % 7), seed ^ 0xABCD).is_multiple_of(151);
            // gentle darkening toward the edges
            let ex = (lx as f32).min(r.w - lx as f32).min(ly as f32).min(r.h - ly as f32);
            let edge = if ex < 14.0 { (14.0 - ex) * 0.45 } else { 0.0 };
            let d = n * 3.4 - edge + if fibre { -5.0 } else { 0.0 };
            cv.set(x, y, Rgb(clamp8(base.0 as f32 + d), clamp8(base.1 as f32 + d), clamp8(base.2 as f32 + d * 0.92)));
        }
    }
}

/* ---------------- the day: a tear-off pad (日めくり) ---------------- */

const BIND: f32 = 34.0;

fn page_rect(b: R, s: f32) -> R {
    R { x: b.x + 12.0 * s, y: b.y + BIND * s, w: b.w - 24.0 * s, h: b.h - BIND * s - 18.0 * s }
}

/// Backing board, the sheets underneath, and the binding with its rings.
fn pad(cv: &mut Canvas, b: R, s: f32, k: &Ink) {
    drop_shadow(cv, R { x: b.x + 4.0 * s, y: b.y + 6.0 * s, w: b.w - 8.0 * s, h: b.h - 6.0 * s }, 7, 1.8, s);
    let pr = page_rect(b, s);
    // the stack: a few sheets peeking out below (only their visible bottom edges)
    for i in (1..=4).rev() {
        let d = i as f32 * 3.2 * s;
        let c = mix(k.sheet, k.line, 0.18 + 0.1 * i as f32);
        cv.rect(pr.x + d * 0.15, pr.y + pr.h - 2.0 * s, pr.w, d + 2.0 * s, c);
        cv.rect(pr.x + pr.w, pr.y + 4.0 * s, d * 0.15, pr.h, c);
        cv.rect(pr.x + d * 0.15, pr.y + pr.h + d - s, pr.w, s.max(1.0), mix(c, k.ink, 0.12));
    }
    // binding board
    let band = mix(k.red, Rgb(0, 0, 0), 0.38);
    cv.round_rect(b.x, b.y, b.w, BIND * s + 8.0 * s, 5.0 * s, band);
    cv.rect(b.x, b.y + BIND * s + 2.0 * s, b.w, 6.0 * s, mix(band, Rgb(0, 0, 0), 0.25));
    for i in 0..2 {
        let rx = b.x + b.w * (0.34 + 0.32 * i as f32);
        let ry = b.y + BIND * s * 0.48;
        cv.circle(rx, ry, 7.0 * s, mix(band, Rgb(0, 0, 0), 0.45));
        cv.circle(rx, ry, 4.6 * s, Rgb(188, 176, 158));
        cv.circle(rx - 1.2 * s, ry - 1.4 * s, 1.6 * s, Rgb(240, 232, 218));
    }
}

/// Scraps of earlier pages still caught in the binding: the other half of yesterday's tear.
fn stub(cv: &mut Canvas, b: R, s: f32, k: &Ink, day: i64) {
    let pr = page_rect(b, s);
    let seed = day_seed(add_days(day, -1));
    let top = pr.y;
    let mut x = pr.x;
    while x < pr.x + pr.w {
        let h = tear(x - pr.x, s, seed);
        cv.rect(x, top - 1.0, 1.0, h + 1.0, mix(k.sheet, k.line, 0.22));
        cv.rect(x, top + h - 1.2 * s, 1.0, 1.2 * s, mix(k.sheet, Rgb(255, 255, 255), 0.5));
        x += 1.0;
    }
    // the shadow the scraps cast on today's page
    cv.alpha = 0.10;
    let mut x = pr.x;
    while x < pr.x + pr.w {
        let h = tear(x - pr.x, s, seed);
        cv.rect(x, top + h, 1.0, 2.0 * s, Rgb(0, 0, 0));
        x += 1.0;
    }
    cv.alpha = 1.0;
}

/// One page of the pad, for `day`.
#[allow(clippy::too_many_arguments)]
fn page(cv: &mut Canvas, pr: R, s: f32, k: &Ink, f: &Fonts, data: &mut Data, day: i64, now: i64, st: Option<&CardState>, hits: &mut Hits) {
    let d = date_of(day);
    paper(cv, pr, k.sheet, day_seed(day));
    let tr = crate::tradition::of(&crate::tradition::style(), d, now, k.red);
    let band = tr.as_ref().map(|t| t.band).unwrap_or(k.red);

    // month ribbon
    let rib = 90.0 * s;
    let ry0 = pr.y + 17.0 * s; // below the deepest tear of the scraps
    cv.rect(pr.x, ry0, pr.w, rib, band);
    if let Some(t) = &tr {
        if t.pattern {
            star_pattern(cv, R { x: pr.x, y: ry0, w: pr.w, h: rib }, 26.0 * s, k.on_red);
        }
        let soft = mix(k.on_red, band, 0.25);
        tput(cv, f, true, 40.0 * s, pr.x + 26.0 * s, ry0 + 52.0 * s, &t.title, k.on_red, 0.0);
        tput(cv, f, false, 14.0 * s, pr.x + 28.0 * s, ry0 + 78.0 * s, &t.sub, soft, 0.0);
        tput(cv, f, false, 17.0 * s, pr.x + pr.w - 24.0 * s, ry0 + 42.0 * s, &t.right, k.on_red, 1.0);
        tput(cv, f, false, 13.0 * s, pr.x + pr.w - 24.0 * s, ry0 + 70.0 * s, &t.right_sub, soft, 1.0);
    } else {
    let month = format!("{}月", kanji_num(d.month()));
    put(cv, f.serif_bold(&month), 42.0 * s, pr.x + 26.0 * s, ry0 + 54.0 * s, &month, k.on_red, 0.0);
    let sub = format!("{}  ·  {}", MONTH_JA[d.month0() as usize], d.format("%B"));
    put(cv, f.serif(&sub), 14.0 * s, pr.x + 28.0 * s, ry0 + 78.0 * s, &sub, mix(k.on_red, k.red, 0.25), 0.0);
    let era = reiwa(d.year());
    put(cv, f.serif(&era), 17.0 * s, pr.x + pr.w - 24.0 * s, ry0 + 42.0 * s, &era, k.on_red, 1.0);
    if let Some(l) = lunar(d) {
        put(cv, f.serif(&l.year), 14.0 * s, pr.x + pr.w - 24.0 * s, ry0 + 70.0 * s, &l.year, mix(k.on_red, k.red, 0.25), 1.0);
    }
    }

    // the date
    let num = d.day().to_string();
    let wdn = d.weekday().num_days_from_sunday();
    let col = match &tr {
        Some(t) => if t.holy_dow == Some(wdn) { t.holy } else { k.ink },
        None => weekday_color(k, d),
    };
    let base = ry0 + rib + 232.0 * s;
    let big = f.serif_bold(&num);
    let w = put(cv, big, 236.0 * s, pr.x + pr.w / 2.0, base, &num, col, 0.5);
    hits.areas.push((R { x: pr.x + (pr.w - w) / 2.0, y: base - 180.0 * s, w, h: 190.0 * s }, Hit::OpenDay(day)));

    let wd = d.weekday().num_days_from_sunday() as usize;
    let cy = base + 62.0 * s;
    if let Some(t) = &tr {
        let (a, b) = (crate::tradition::visual(&t.day_a), crate::tradition::visual(&t.day_b));
        let fa = tfont(f, &t.day_a, false);
        let fb = tfont(f, &t.day_b, false);
        let wa = measure(fa, 25.0 * s, &a);
        let wb = if b.is_empty() { 0.0 } else { measure(fb, 25.0 * s, &b) };
        let gap = if b.is_empty() { 0.0 } else { 32.0 * s };
        let x = pr.x + (pr.w - wa - wb - gap) / 2.0;
        text(cv, fa, 25.0 * s, x, cy, &a, col);
        if !b.is_empty() {
            cv.circle(x + wa + gap / 2.0, cy - 9.0 * s, 2.6 * s, band);
            text(cv, fb, 25.0 * s, x + wa + gap, cy, &b, col);
        }
        let en = if t.day_b == d.format("%A").to_string() { d.format("%-d %B %Y").to_string() } else { d.format("%A, %-d %B %Y").to_string() };
        put(cv, &f.regular, 14.0 * s, pr.x + pr.w / 2.0, cy + 27.0 * s, &en, k.mute, 0.5);
    } else {
    let ja = format!("{}曜日", WEEK_JA[wd]);
    let zh = format!("星期{}", WEEK_ZH[wd]);
    let fj = f.serif(&ja);
    let wj = measure(fj, 25.0 * s, &ja);
    let fz = f.serif(&zh);
    let wz = measure(fz, 25.0 * s, &zh);
    let gap = 32.0 * s;
    let x = pr.x + (pr.w - wj - wz - gap) / 2.0;
    text(cv, fj, 25.0 * s, x, cy, &ja, col);
    cv.circle(x + wj + gap / 2.0, cy - 9.0 * s, 2.6 * s, k.red);
    text(cv, fz, 25.0 * s, x + wj + gap, cy, &zh, col);
    put(cv, &f.regular, 14.0 * s, pr.x + pr.w / 2.0, cy + 27.0 * s, &d.format("%A, %-d %B %Y").to_string(), k.mute, 0.5);
    }

    // lunar date, solar term, seal
    let ry = cy + 50.0 * s;
    cv.rect(pr.x + 32.0 * s, ry, pr.w - 64.0 * s, (1.0 * s).max(1.0), k.line);
    cv.rect(pr.x + 32.0 * s, ry + 4.0 * s, pr.w - 64.0 * s, (1.0 * s).max(1.0), k.line);
    let sz = 48.0 * s;
    let sx = pr.x + pr.w - 34.0 * s - sz;
    let sy = ry + 18.0 * s;
    if let Some(t) = &tr {
        tput(cv, f, false, 19.0 * s, pr.x + 34.0 * s, ry + 38.0 * s, &t.line1, k.ink, 0.0);
        tput(cv, f, false, 15.0 * s, pr.x + 34.0 * s, ry + 64.0 * s, &t.line2, k.mute, 0.0);
        draw_seal(cv, t.seal, sx, sy, sz, band, k.on_red);
    } else {
    if let Some(l) = lunar(d) {
        let t = format!("農曆  {}{}", l.month, l.day);
        put(cv, f.serif(&t), 19.0 * s, pr.x + 34.0 * s, ry + 38.0 * s, &t, k.ink, 0.0);
    }
    let term = match solar_term(d) {
        Some(t) => Some((format!("今日  {t}"), k.red)),
        None => next_term(d, 20).map(|(td, t)| (format!("{t}  {}月{}日", td.month(), td.day()), k.mute)),
    };
    if let Some((t, c)) = term {
        put(cv, f.serif(&t), 15.0 * s, pr.x + 34.0 * s, ry + 64.0 * s, &t, c, 0.0);
    }
    cv.round_rect(sx, sy, sz, sz, 6.0 * s, k.red);
    let seal = f.serif_bold("記憶");
    put(cv, seal, 17.0 * s, sx + sz / 2.0, sy + 22.0 * s, "記", k.on_red, 0.5);
    put(cv, seal, 17.0 * s, sx + sz / 2.0, sy + 41.0 * s, "憶", k.on_red, 0.5);
    }

    // the day's plans
    let ly0 = ry + 96.0 * s;
    cv.rect(pr.x + 32.0 * s, ly0 - 20.0 * s, pr.w - 64.0 * s, (1.0 * s).max(1.0), k.line);
    let list = data.range(day, add_days(day, 1));
    let mut ly = ly0 + 6.0 * s;
    let bottom = pr.y + pr.h - 14.0 * s;
    if list.is_empty() {
        put(cv, f.serif("予定なし"), 15.0 * s, pr.x + 34.0 * s, ly, "予定なし", k.faint, 0.0);
        put(cv, &f.regular, 13.0 * s, pr.x + 34.0 * s + measure(f.serif("予定なし"), 15.0 * s, "予定なし") + 10.0 * s, ly, "Nothing planned", k.faint, 0.0);
    }
    let lines = (((bottom - ly) / (25.0 * s)).floor() as usize + 1).max(1);
    let show = if list.len() > lines { lines - 1 } else { lines };
    for (i, e) in list.iter().take(show).enumerate() {
        let hit = match &e.note {
            Some(n) => Hit::Note(n.clone()),
            None => Hit::Item(i),
        };
        let r = R { x: pr.x + 26.0 * s, y: ly - 17.0 * s, w: pr.w - 52.0 * s, h: 24.0 * s };
        if let Some(st) = st {
            if st.live && st.hover.as_ref() == Some(&hit) && e.note.is_some() {
                cv.round_rect(r.x, r.y, r.w, r.h, 5.0 * s, k.wash);
            }
            if st.live {
                hits.areas.push((r, hit));
            }
        }
        let past = !e.all_day && e.end.max(e.start) < now;
        let mc = if past { k.faint } else { k.mute };
        let time = when_label(e, day);
        let tf = if time.chars().any(|ch| ch as u32 > 0x2E80) { f.serif(&time) } else { &f.regular };
        put(cv, tf, 13.0 * s, pr.x + 34.0 * s, ly, &time, mc, 0.0);
        entry_line(cv, k, f, s, e, pr.x + 110.0 * s, ly, pr.x + pr.w - 34.0 * s, 15.0 * s, past);
        ly += 25.0 * s;
    }
    if list.len() > show {
        put(cv, &f.regular, 13.0 * s, pr.x + 126.0 * s, ly, &format!("+{} more", list.len() - show), k.mute, 0.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn day_view(cv: &mut Canvas, b: R, s: f32, k: &Ink, f: &Fonts, data: &mut Data, st: &CardState, now: i64, hits: &mut Hits) {
    pad(cv, b, s, k);
    page(cv, page_rect(b, s), s, k, f, data, st.day, now, Some(st), hits);
    stub(cv, b, s, k, st.day);
}

/* ---------------- tearing a page off ---------------- */

/// A torn-off page: its pixels and how much of each is paper (the torn top edge is jagged).
pub struct Sprite {
    pub cv: Canvas,
    pub mask: Vec<f32>,
    pub rect: R,
}

/// Renders `day`'s page as a loose sheet, torn along that day's edge.
pub fn page_sprite(lay: &Layout, dark: bool, f: &Fonts, data: &mut Data, day: i64, now: i64) -> Sprite {
    let s = lay.s;
    let k = ink(dark);
    let pr = page_rect(lay.body, s);
    let r = R { x: pr.x.floor(), y: pr.y.floor(), w: pr.w.ceil() + 1.0, h: pr.h.ceil() + 1.0 };
    let mut cv = Canvas::region(r.x as i32, r.y as i32, r.w as u32, r.h as u32, k.sheet);
    let mut hits = Hits::default();
    page(&mut cv, pr, s, &k, f, data, day, now, None, &mut hits);
    let seed = day_seed(day);
    let (w, h) = (r.w as usize, r.h as usize);
    let mut mask = vec![0f32; w * h];
    for x in 0..w {
        let edge = tear(x as f32 + r.x - pr.x, s, seed);
        for y in 0..h {
            let a = (y as f32 + 0.5 - edge).clamp(0.0, 1.0);
            mask[y * w + x] = a;
            // torn fibres: a lighter, fuzzy rim
            let rim = y as f32 - edge;
            if (0.0..1.6 * s).contains(&rim) {
                let i = (y * w + x) * 3;
                let fuzz = (hash2(x as i32, y as i32, seed) & 0xFF) as f32 / 255.0;
                let t = 0.35 + 0.35 * fuzz;
                for c in 0..3 {
                    cv.px[i + c] = clamp8(cv.px[i + c] as f32 + (255.0 - cv.px[i + c] as f32) * t);
                }
            }
        }
    }
    Sprite { cv, mask, rect: r }
}

/// Draws the falling page at progress p (0..1): it tears from the left, hangs by the right corner
/// for a moment, then drops away, turning and fading, with a soft shadow and the curl darkening.
/// Where the falling page is at progress p (0..1).
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub theta: f32,
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
    pub fade: f32,
    pub curl: f32,
}

/// It tears from the left, hangs by the top-right corner for a moment, then drops away,
/// turning and fading.
pub fn rip_pose(p: f32, s: f32) -> Pose {
    let deg = std::f32::consts::PI / 180.0;
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // The tear: the page lets go along the perforation and swings on its last corner…
    let tear = smooth(0.0, 0.32, p);
    // …then falls: gravity, a sideways drift, a gentle flutter as the air catches it.
    let f = ((p - 0.22) / 0.78).clamp(0.0, 1.0);
    let flutter = 3.5 * deg * (std::f32::consts::TAU * 1.4 * f).sin() * f * (1.0 - f) * 4.0;
    Pose {
        theta: -10.0 * deg * tear - 20.0 * deg * f.powf(1.15) + flutter,
        dx: 80.0 * s * f.powf(1.1),
        dy: 4.0 * s * tear + 950.0 * s * f * f,
        scale: 1.0 + 0.05 * f,
        fade: 1.0 - smooth(0.55, 1.0, f),
        curl: (0.3 * tear - 0.08 * f).max(0.0),
    }
}

impl Sprite {
    /// Screen position of sprite pixel (u, v) in this pose.
    pub fn place(&self, pose: &Pose, u: f32, v: f32) -> (f32, f32) {
        let r = self.rect;
        let (sn, cs) = pose.theta.sin_cos();
        let (a, b) = ((u - r.w) * pose.scale, v * pose.scale);
        (r.x + r.w + pose.dx + a * cs - b * sn, r.y + pose.dy + a * sn + b * cs)
    }

    /// RGBA for the GPU: the page with its torn edge as transparency.
    pub fn rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.mask.len() * 4);
        for (i, a) in self.mask.iter().enumerate() {
            out.extend_from_slice(&[self.cv.px[i * 3], self.cv.px[i * 3 + 1], self.cv.px[i * 3 + 2], (a * 255.0) as u8]);
        }
        out
    }

    /// RGBA of the page's soft shadow (blurred silhouette), same size, with `pad` px around it.
    pub fn shadow_rgba(&self, pad: usize) -> (Vec<u8>, usize, usize) {
        let (w, h) = (self.rect.w as usize, self.rect.h as usize);
        let (sw, sh) = (w + 2 * pad, h + 2 * pad);
        let mut a = vec![0f32; sw * sh];
        for y in 0..h {
            for x in 0..w {
                a[(y + pad) * sw + x + pad] = self.mask[y * w + x];
            }
        }
        // two box-blur passes, each direction
        let r = (pad / 2).max(1);
        for _ in 0..2 {
            let mut t = vec![0f32; sw * sh];
            for y in 0..sh {
                let mut acc = 0.0;
                for x in 0..sw + r {
                    if x < sw {
                        acc += a[y * sw + x];
                    }
                    if x > 2 * r && x - 2 * r - 1 < sw {
                        acc -= a[y * sw + x - 2 * r - 1];
                    }
                    if x >= r && x - r < sw {
                        t[y * sw + x - r] = acc / (2 * r + 1) as f32;
                    }
                }
            }
            for x in 0..sw {
                let mut acc = 0.0;
                for y in 0..sh + r {
                    if y < sh {
                        acc += t[y * sw + x];
                    }
                    if y > 2 * r && y - 2 * r - 1 < sh {
                        acc -= t[(y - 2 * r - 1) * sw + x];
                    }
                    if y >= r && y - r < sh {
                        a[(y - r) * sw + x] = acc / (2 * r + 1) as f32;
                    }
                }
            }
        }
        let mut out = Vec::with_capacity(sw * sh * 4);
        for v in a {
            out.extend_from_slice(&[0, 0, 0, (v.clamp(0.0, 1.0) * 255.0) as u8]);
        }
        (out, sw, sh)
    }
}

/// Software version of the falling page (used for the preview video and tests; the live
/// calendar draws the same pose on the GPU).
#[allow(dead_code)] // used by the wallpaper tests
pub fn rip_frame(dst: &mut Canvas, sp: &Sprite, p: f32, s: f32) {
    let r = sp.rect;
    let (pivx, pivy) = (r.w, 0.0); // the top-right corner holds on longest
    let Pose { theta, dx, dy, scale, fade, curl } = rip_pose(p, s);
    let (sn, cs) = theta.sin_cos();
    let ox = r.x + pivx + dx;
    let oy = r.y + pivy + dy;
    // forward: q = o + scale * R(θ) * (u - piv)
    let fwd = |u: f32, v: f32| {
        let (a, b) = ((u - pivx) * scale, (v - pivy) * scale);
        (ox + a * cs - b * sn, oy + a * sn + b * cs)
    };
    let inv = |qx: f32, qy: f32| {
        let (a, b) = ((qx - ox) / scale, (qy - oy) / scale);
        (a * cs + b * sn + pivx, -a * sn + b * cs + pivy)
    };
    let corners = [fwd(0.0, 0.0), fwd(r.w, 0.0), fwd(0.0, r.h), fwd(r.w, r.h)];
    let pad = 16.0 * s;
    let (x0, x1) = (corners.iter().map(|c| c.0).fold(f32::MAX, f32::min) - pad, corners.iter().map(|c| c.0).fold(f32::MIN, f32::max) + pad);
    let (y0, y1) = (corners.iter().map(|c| c.1).fold(f32::MAX, f32::min) - pad, corners.iter().map(|c| c.1).fold(f32::MIN, f32::max) + pad);
    let (cx0, cy0, cw, ch) = dst.screen_rect();
    let (ax, ay) = ((x0.floor() as i32).max(cx0), (y0.floor() as i32).max(cy0));
    let (bx, by) = ((x1.ceil() as i32).min(cx0 + cw as i32), (y1.ceil() as i32).min(cy0 + ch as i32));
    let (w, h) = (r.w as usize, r.h as usize);
    let m = |u: f32, v: f32| -> f32 {
        if u < 0.0 || v < 0.0 || u >= (w - 1) as f32 || v >= (h - 1) as f32 {
            return 0.0;
        }
        sp.mask[v as usize * w + u as usize]
    };
    // shadow (lifted sheets cast a wider, softer one)
    let lift = (p * 3.0).min(1.0);
    let (sx, sy) = (6.0 * s * lift + 3.0 * s, 12.0 * s * lift + 3.0 * s);
    let blur = 4.0 * s * lift + 1.0;
    for y in ay..by {
        for x in ax..bx {
            let (u, v) = inv(x as f32 + 0.5 - sx, y as f32 + 0.5 - sy);
            let a = (m(u, v) + m(u - blur, v) + m(u + blur, v) + m(u, v - blur) + m(u, v + blur)) / 5.0;
            if a > 0.0 {
                dst.blend_at(x, y, Rgb(0, 0, 0), a * 0.2 * fade);
            }
        }
    }
    // the sheet
    for y in ay..by {
        for x in ax..bx {
            let (u, v) = inv(x as f32 + 0.5, y as f32 + 0.5);
            if u < 0.0 || v < 0.0 || u >= (w - 1) as f32 || v >= (h - 1) as f32 {
                continue;
            }
            let (iu, iv) = (u.floor(), v.floor());
            let (fu, fv) = (u - iu, v - iv);
            let (iu, iv) = (iu as usize, iv as usize);
            let idx = |xx: usize, yy: usize| yy * w + xx;
            let wts = [(1.0 - fu) * (1.0 - fv), fu * (1.0 - fv), (1.0 - fu) * fv, fu * fv];
            let ps = [idx(iu, iv), idx(iu + 1, iv), idx(iu, iv + 1), idx(iu + 1, iv + 1)];
            let a: f32 = ps.iter().zip(wts).map(|(&i, wt)| sp.mask[i] * wt).sum();
            if a <= 0.0 {
                continue;
            }
            let mut c = [0f32; 3];
            for (&i, wt) in ps.iter().zip(wts) {
                for (ch, cc) in c.iter_mut().enumerate() {
                    *cc += sp.cv.px[i * 3 + ch] as f32 * wt;
                }
            }
            // the curl: the free (left, lower) part of the sheet turns away from the light
            let away = ((pivx - u) / r.w).clamp(0.0, 1.0) * 0.7 + (v / r.h) * 0.3;
            let shade = 1.0 - curl * away;
            let col = Rgb(clamp8(c[0] * shade), clamp8(c[1] * shade), clamp8(c[2] * shade));
            dst.blend_at(x, y, col, a * fade);
        }
    }
}

/* ---------------- tabs ---------------- */

fn tabs(cv: &mut Canvas, lay: &Layout, k: &Ink, f: &Fonts, st: &CardState, hits: &mut Hits) {
    let s = lay.s;
    let t = lay.tabs;
    let items = [(Tab::Day, "日", "Day", Hit::TabDay), (Tab::Month, "月", "Month", Hit::TabMonth)];
    let mut x = t.x + 14.0 * s;
    let mut spans = vec![];
    for (tab, ja, en, hit) in items {
        let on = st.tab == tab;
        let hov = st.live && st.hover.as_ref() == Some(&hit);
        let col = if on || hov { k.ink } else { k.mute };
        let w1 = put(cv, f.serif_bold(ja), 21.0 * s, x, t.y + 28.0 * s, ja, if on { k.red } else { col }, 0.0);
        let w2 = put(cv, &f.regular, 15.0 * s, x + w1 + 7.0 * s, t.y + 27.0 * s, en, col, 0.0);
        let w = w1 + 7.0 * s + w2;
        spans.push((tab, x, w));
        hits.areas.push((R { x: x - 10.0 * s, y: t.y, w: w + 20.0 * s, h: t.h }, hit));
        x += w + 34.0 * s;
    }
    // the underline glides between the tabs
    let find = |tab: Tab| spans.iter().find(|(t2, _, _)| *t2 == tab).map(|&(_, x, w)| (x, w)).unwrap();
    let (mut ux, mut uw) = find(st.tab);
    if let Some((old, p)) = st.tab_fade {
        let (ox, ow) = find(old);
        let e = ease(p);
        ux = ox + (ux - ox) * e;
        uw = ow + (uw - ow) * e;
    }
    cv.round_rect(ux, t.y + 37.0 * s, uw, 2.5 * s, 1.2 * s, k.red);

    // ‹ today ›
    if st.live {
        let today_label = "今日";
        let lw = measure(f.serif_bold(today_label), 15.0 * s, today_label) + 20.0 * s;
        let right = t.x + t.w - 10.0 * s;
        let next = R { x: right - 34.0 * s, y: t.y + 4.0 * s, w: 34.0 * s, h: 34.0 * s };
        let tod = R { x: next.x - lw - 4.0 * s, y: t.y + 6.0 * s, w: lw, h: 30.0 * s };
        let prev = R { x: tod.x - 38.0 * s, y: t.y + 4.0 * s, w: 34.0 * s, h: 34.0 * s };
        // + adds to the day on show
        let add = R { x: prev.x - 46.0 * s, y: t.y + 4.0 * s, w: 34.0 * s, h: 34.0 * s };
        let day = if st.tab == Tab::Day { st.day } else { st.sel };
        let hit = Hit::Add(day);
        let hov = st.hover.as_ref() == Some(&hit);
        if hov {
            cv.round_rect(add.x, add.y, add.w, add.h, 17.0 * s, k.wash);
        }
        let (cx, cy) = (add.x + add.w / 2.0, add.y + add.h / 2.0);
        let col = if hov { k.red } else { k.mute };
        cv.line(cx - 6.5 * s, cy, cx + 6.5 * s, cy, 1.7 * s, col);
        cv.line(cx, cy - 6.5 * s, cx, cy + 6.5 * s, 1.7 * s, col);
        hits.areas.push((add, hit));
        for (r, hit, dir) in [(prev, Hit::Prev, -1.0f32), (next, Hit::Next, 1.0)] {
            let hov = st.hover.as_ref() == Some(&hit);
            if hov {
                cv.round_rect(r.x, r.y, r.w, r.h, 17.0 * s, k.wash);
            }
            let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            let col = if hov { k.ink } else { k.mute };
            cv.line(cx - dir * 3.5 * s, cy - 7.0 * s, cx + dir * 3.5 * s, cy, 1.6 * s, col);
            cv.line(cx + dir * 3.5 * s, cy, cx - dir * 3.5 * s, cy + 7.0 * s, 1.6 * s, col);
            hits.areas.push((r, hit));
        }
        let hov = st.hover.as_ref() == Some(&Hit::Title);
        if hov {
            cv.round_rect(tod.x, tod.y, tod.w, tod.h, 15.0 * s, k.wash);
        }
        put(cv, f.serif_bold(today_label), 15.0 * s, tod.x + tod.w / 2.0, tod.y + 20.0 * s, today_label, if hov { k.ink } else { k.mute }, 0.5);
        hits.areas.push((tod, Hit::Title));
    }
}

/// The tabbed calendar (tabs + Day or Month), cross-fading between tabs.
pub fn desk(cv: &mut Canvas, lay: &Layout, k: &Ink, f: &Fonts, data: &mut Data, st: &CardState, now: i64) -> Hits {
    let s = lay.s;
    let mut hits = Hits::default();
    let body = |cv: &mut Canvas, data: &mut Data, tab: Tab, dy: f32, hits: &mut Hits| {
        let b = R { y: lay.body.y + dy, ..lay.body };
        match tab {
            Tab::Day => day_view(cv, b, s, k, f, data, st, now, hits),
            Tab::Month => month_view(cv, b, s, k, f, data, st, now, hits),
        }
    };
    match st.tab_fade {
        Some((old, p)) if old != st.tab => {
            let e = ease(p);
            let mut ignore = Hits::default();
            cv.fade = 1.0 - e;
            body(cv, data, old, -8.0 * s * e, &mut ignore);
            cv.fade = e;
            body(cv, data, st.tab, 10.0 * s * (1.0 - e), &mut hits);
            cv.fade = 1.0;
        }
        _ => body(cv, data, st.tab, 0.0, &mut hits),
    }
    tabs(cv, lay, k, f, st, &mut hits);
    hits
}

/* ---------------- the week (予定) ---------------- */

pub fn agenda(cv: &mut Canvas, lay: &Layout, k: &Ink, f: &Fonts, data: &mut Data, now: i64) {
    let s = lay.s;
    let a = lay.agenda;
    let today = day_start(now);
    let head = "予定";
    let hw = put(cv, f.serif_bold(head), 34.0 * s, a.x, a.y + 44.0 * s, head, k.ink, 0.0);
    put(cv, &f.regular, 15.0 * s, a.x + hw + 14.0 * s, a.y + 42.0 * s, "This week", k.mute, 0.0);
    cv.rect(a.x, a.y + 64.0 * s, a.w, (1.0 * s).max(1.0), k.line);

    let days: Vec<i64> = (0..8).map(|i| add_days(today, i)).collect();
    let all = data.range(today, add_days(today, 8));
    let per = bucket(&all, &days);
    let mut y = a.y + 104.0 * s;
    let row = 31.0 * s;
    // 余白: spare notes at the foot of the column
    let spare: Vec<(String, String)> = data.notes.iter().filter(|n| n.spare && !n.hidden()).map(|n| (n.display_title().to_string(), n.color_key().to_string())).collect();
    let spare_rows = spare.len().min(5);
    let spare_h = if spare_rows > 0 { 44.0 * s + row * spare_rows as f32 } else { 0.0 };
    let bottom = a.y + a.h - 10.0 * s - spare_h;
    let total: usize = per.iter().map(|v| v.len()).sum();
    let mut shown = 0;
    if total == 0 {
        put(cv, f.serif("今週は予定なし"), 18.0 * s, a.x, y, "今週は予定なし", k.mute, 0.0);
        put(cv, &f.regular, 15.0 * s, a.x, y + 26.0 * s, "Nothing planned this week.", k.faint, 0.0);
    }
    'days: for (day, list) in days.iter().zip(per.iter()) {
        if list.is_empty() {
            continue;
        }
        if y + row * 2.0 > bottom {
            break;
        }
        let d = date_of(*day);
        let rel = (day - today) / DAY;
        let ja = match rel {
            0 => "今日".to_string(),
            1 => "明日".to_string(),
            _ => format!("{}日 ({})", d.day(), WEEK_JA[d.weekday().num_days_from_sunday() as usize]),
        };
        let en = match rel {
            0 => "Today".to_string(),
            1 => "Tomorrow".to_string(),
            _ => d.format("%A").to_string(),
        };
        let wcol = if rel <= 1 { k.red } else { weekday_color(k, d) };
        let w = put(cv, f.serif_bold(&ja), 18.0 * s, a.x, y, &ja, wcol, 0.0);
        put(cv, &f.regular, 14.0 * s, a.x + w + 10.0 * s, y, &en, k.mute, 0.0);
        y += row;
        for e in list {
            if y > bottom {
                break 'days;
            }
            let past = !e.all_day && e.end.max(e.start) < now && *day == today;
            let mc = if past { k.faint } else { k.mute };
            let time = when_label(e, *day);
            let tf = if time.chars().any(|ch| ch as u32 > 0x2E80) { f.serif(&time) } else { &f.regular };
            put(cv, tf, 14.0 * s, a.x, y, &time, mc, 0.0);
            entry_line(cv, k, f, s, e, a.x + 84.0 * s, y, a.x + a.w, 16.0 * s, past);
            y += row;
            shown += 1;
        }
        y += 14.0 * s;
    }
    if shown < total && shown > 0 {
        put(cv, &f.regular, 14.0 * s, a.x + 102.0 * s, y.min(bottom + row), &format!("+{} more", total - shown), k.mute, 0.0);
    }
    if spare_rows > 0 {
        let mut y = a.y + a.h - spare_h + 24.0 * s;
        cv.rect(a.x, y - 22.0 * s, a.w, (1.0 * s).max(1.0), k.line);
        let w = put(cv, f.serif_bold("余白"), 18.0 * s, a.x, y + 6.0 * s, "余白", k.ink, 0.0);
        put(cv, &f.regular, 14.0 * s, a.x + w + 10.0 * s, y + 6.0 * s, "Spare", k.mute, 0.0);
        y += row + 6.0 * s;
        for (i, (title, color)) in spare.iter().take(spare_rows).enumerate() {
            if i == spare_rows - 1 && spare.len() > spare_rows {
                put(cv, &f.regular, 14.0 * s, a.x + 18.0 * s, y, &format!("+{} more", spare.len() - spare_rows + 1), k.mute, 0.0);
                break;
            }
            cv.circle(a.x + 3.0 * s, y - 5.5 * s, 3.2 * s, note_ink(k, color));
            let t = fit(&f.regular, 16.0 * s, title, a.w - 18.0 * s);
            let tf = if t.chars().any(|ch| ch as u32 > 0x2E80) { f.serif(&t) } else { &f.regular };
            put(cv, tf, 16.0 * s, a.x + 18.0 * s, y, &t, k.ink, 0.0);
            y += row;
        }
    }
    put(cv, &f.regular, 12.0 * s, a.x, a.y + a.h + 34.0 * s, &format!("Memory · {}", hm(now)), k.faint, 0.0);
}

/* ---------------- the month card ---------------- */

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Day,
    Month,
}

/// What the calendar shows: which tab, which day / month, and the interactive bits.
#[derive(Clone, Debug, PartialEq)]
pub struct CardState {
    pub tab: Tab,
    /// The page on the Day tab (until it's torn off, yesterday's stays up).
    pub day: i64,
    /// Tab change: (previous tab, progress)
    pub tab_fade: Option<(Tab, f32)>,
    /// A page being torn off: (the page's day, progress 0..1)
    pub rip: Option<(i64, f32)>,
    pub month: (i32, u32),
    pub sel: i64,
    pub hover: Option<Hit>,
    /// Month slide: (previous month, direction, progress 0..1)
    pub slide: Option<((i32, u32), f32, f32)>,
    /// Selection glide: (from cell index, progress)
    pub glide: Option<(usize, f32)>,
    pub week_start: u32,
    /// Draw the arrows (only on the live card).
    pub live: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    TabDay,
    TabMonth,
    OpenDay(i64),
    Prev,
    Next,
    Title,
    Day(i64),
    Note(String),
    Item(usize),
    /// + : add something to this day in Memory.
    Add(i64),
}

#[derive(Default)]
pub struct Hits {
    pub areas: Vec<(R, Hit)>,
}

impl Hits {
    pub fn at(&self, x: f32, y: f32) -> Option<Hit> {
        self.areas.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h.clone())
    }
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

struct Geo {
    x: f32,
    top: f32,
    cw: f32,
    rh: f32,
}

impl Geo {
    fn cell(&self, i: usize) -> R {
        R { x: self.x + self.cw * (i % 7) as f32, y: self.top + self.rh * (i / 7) as f32, w: self.cw, h: self.rh }
    }
}

#[allow(clippy::too_many_arguments)]
fn month_view(cv: &mut Canvas, c: R, s: f32, k: &Ink, f: &Fonts, data: &mut Data, st: &CardState, now: i64, hits: &mut Hits) {
    sheet(cv, c, k, s);
    let pad = 26.0 * s;
    let today = day_start(now);
    let (y, m) = st.month;
    let first = NaiveDate::from_ymd_opt(y, m, 1).unwrap();

    // header (cross-fades with the slide)
    let style = crate::tradition::style();
    let holy = crate::tradition::of(&style, date_of(today), today, k.red).map(|t| (t.holy_dow, t.holy));
    let draw_head = |cv: &mut Canvas, mon: (i32, u32), alpha: f32, dx: f32| {
        cv.alpha = alpha;
        let d1 = NaiveDate::from_ymd_opt(mon.0, mon.1, 1).unwrap();
        if style != "east" {
            let mid = NaiveDate::from_ymd_opt(mon.0, mon.1, 15).unwrap_or(d1);
            let t = crate::tradition::of(&style, mid, crate::time::from_local(mid.and_hms_opt(12, 0, 0).unwrap_or_default()), k.red);
            let mj = d1.format("%B").to_string();
            let w = put(cv, f.serif_bold(&mj), 34.0 * s, c.x + pad + dx, c.y + 56.0 * s, &mj, k.ink, 0.0);
            let sub = t.map(|t| if style == "buddhist" { t.right } else if t.title == mj { t.sub } else { t.title }).filter(|x| style != "simple" && !x.is_empty());
            let mut w2 = 0.0;
            if let Some(sub) = sub {
                w2 = tput(cv, f, false, 18.0 * s, c.x + pad + w + 12.0 * s + dx, c.y + 54.0 * s, &sub, band_at(&style, k), 0.0) + 12.0 * s;
            }
            put(cv, &f.regular, 15.0 * s, c.x + pad + w + w2 + 12.0 * s + dx, c.y + 53.0 * s, &mon.0.to_string(), k.mute, 0.0);
        } else {
        let mj = format!("{}月", kanji_num(mon.1));
        let w = put(cv, f.serif_bold(&mj), 36.0 * s, c.x + pad + dx, c.y + 56.0 * s, &mj, k.ink, 0.0);
        let sub = MONTH_JA[(mon.1 - 1) as usize];
        let w2 = put(cv, f.serif(sub), 20.0 * s, c.x + pad + w + 12.0 * s + dx, c.y + 54.0 * s, sub, k.red, 0.0);
        put(cv, &f.regular, 15.0 * s, c.x + pad + w + w2 + 24.0 * s + dx, c.y + 53.0 * s, &d1.format("%B %Y").to_string(), k.mute, 0.0);
        }
        cv.alpha = 1.0;
    };
    match st.slide {
        Some((old, dir, p)) => {
            let e = ease(p);
            draw_head(cv, old, 1.0 - e, -dir * 20.0 * s * e);
            draw_head(cv, st.month, e, dir * 20.0 * s * (1.0 - e));
        }
        None => draw_head(cv, st.month, 1.0, 0.0),
    }
    hits.areas.push((R { x: c.x + pad, y: c.y + 18.0 * s, w: 300.0 * s, h: 50.0 * s }, Hit::Title));

    // weekdays
    let geo = Geo { x: c.x + pad, top: c.y + 120.0 * s, cw: (c.w - 2.0 * pad) / 7.0, rh: 60.0 * s };
    for i in 0..7u32 {
        let wd = ((i + st.week_start) % 7) as usize;
        let col = match holy {
            Some((h, c)) => if h == Some(wd as u32) { c } else { k.mute },
            None => match wd {
                0 => k.red,
                6 => k.blue,
                _ => k.mute,
            },
        };
        let lab = if holy.is_some() { ["S", "M", "T", "W", "T", "F", "S"][wd] } else { WEEK_JA[wd] };
        put(cv, f.serif(lab), 15.0 * s, geo.x + geo.cw * (i as f32 + 0.5), c.y + 104.0 * s, lab, col, 0.5);
    }
    cv.rect(c.x + pad, c.y + 114.0 * s, c.w - 2.0 * pad, (1.0 * s).max(1.0), k.line);

    // the grid (slides between months)
    let grid_r = R { x: c.x + 1.0, y: geo.top, w: c.w - 2.0, h: geo.rh * 6.0 };
    let draw_grid = |cv: &mut Canvas, data: &mut Data, mon: (i32, u32), alpha: f32, dx: f32, hits: &mut Hits, live_hits: bool| {
        let days = grid_days(mon.0, mon.1, st.week_start);
        let per = bucket(&data.range(days[0], add_days(days[41], 1)), &days);
        cv.alpha = alpha;
        cv.clip = Some((grid_r.x, grid_r.y, grid_r.w, grid_r.h));
        // selection: a soft wash that glides between days
        if let Some(i) = days.iter().position(|&d| d == st.sel) {
            let to = geo.cell(i);
            let r = match st.glide {
                Some((from, p)) if from != i => {
                    let a = geo.cell(from);
                    let e = ease(p);
                    R { x: a.x + (to.x - a.x) * e, y: a.y + (to.y - a.y) * e, w: to.w, h: to.h }
                }
                _ => to,
            };
            cv.round_rect(r.x + 3.0 * s + dx, r.y + 3.0 * s, r.w - 6.0 * s, r.h - 6.0 * s, 6.0 * s, k.wash);
        }
        for (i, &day) in days.iter().enumerate() {
            let r = geo.cell(i);
            let rx = r.x + dx;
            let d = date_of(day);
            let out = d.month() != mon.1;
            if live_hits {
                if st.hover == Some(Hit::Day(day)) && day != st.sel {
                    cv.alpha = alpha * 0.6;
                    cv.round_rect(rx + 3.0 * s, r.y + 3.0 * s, r.w - 6.0 * s, r.h - 6.0 * s, 6.0 * s, k.wash);
                    cv.alpha = alpha;
                }
                hits.areas.push((r, Hit::Day(day)));
            }
            let cx = rx + r.w / 2.0;
            let num = d.day().to_string();
            let mut col = match holy {
                Some((h, c)) => if h == Some(d.weekday().num_days_from_sunday()) { c } else { k.ink },
                None => weekday_color(k, d),
            };
            if out {
                col = mix(col, k.sheet, 0.62);
            }
            if day == today {
                let sz = 34.0 * s;
                cv.round_rect(cx - sz / 2.0, r.y + 6.0 * s, sz, sz, 5.0 * s, band_at(&style, k));
                col = k.on_red;
            }
            put(cv, f.serif_bold(&num), 19.0 * s, cx, r.y + 30.0 * s, &num, col, 0.5);
            if style == "east" {
                let (lab, term) = lunar_label(d);
                let lc = if term { k.red } else if out { k.faint } else { k.mute };
                put(cv, f.serif(&lab), 11.5 * s, cx, r.y + 50.0 * s, &lab, lc, 0.5);
            } else if let Some((lab, h)) = crate::tradition::cell(&style, d) {
                let lc = if day == today { k.on_red } else if h { band_at(&style, k) } else if out { k.faint } else { k.mute };
                tput(cv, f, false, 11.0 * s, cx, r.y + 50.0 * s, &lab, lc, 0.5);
            }
            let list = &per[i];
            let n = list.len().min(3);
            let gap = 7.0 * s;
            let x0 = cx - gap * (n as f32 - 1.0) / 2.0;
            for (j, e) in list.iter().take(3).enumerate() {
                let dc = match &e.hl {
                    Some(h) => hl_ink(k, h).1,
                    None => note_ink(k, &e.color),
                };
                cv.circle(x0 + gap * j as f32, r.y + 57.0 * s, 2.0 * s, if out { mix(dc, k.sheet, 0.6) } else { dc });
            }
        }
        cv.clip = None;
        cv.alpha = 1.0;
    };
    match st.slide {
        Some((old, dir, p)) => {
            let e = ease(p);
            draw_grid(cv, data, old, 1.0 - e, -dir * 34.0 * s * e, hits, false);
            draw_grid(cv, data, st.month, e, dir * 34.0 * s * (1.0 - e), hits, true);
        }
        None => draw_grid(cv, data, st.month, 1.0, 0.0, hits, true),
    }
    let _ = first;

    // the selected day
    let ty = geo.top + geo.rh * 6.0 + 10.0 * s;
    cv.rect(c.x + pad, ty, c.w - 2.0 * pad, (1.0 * s).max(1.0), k.line);
    let sd = date_of(st.sel);
    let mut label = format!("{}月{}日 ({})", sd.month(), sd.day(), WEEK_JA[sd.weekday().num_days_from_sunday() as usize]);
    if let Some(l) = lunar(sd) {
        label.push_str(&format!("   {}{}", l.month, l.day));
    }
    if let Some(t) = solar_term(sd) {
        label.push_str(&format!("   {t}"));
    }
    let rel = (st.sel - today) / DAY;
    let w = put(cv, f.serif_bold(&label), 17.0 * s, c.x + pad, ty + 32.0 * s, &label, k.ink, 0.0);
    let en = match rel {
        0 => "Today".to_string(),
        1 => "Tomorrow".to_string(),
        -1 => "Yesterday".to_string(),
        _ => sd.format("%A").to_string(),
    };
    put(cv, &f.regular, 14.0 * s, c.x + pad + w + 12.0 * s, ty + 31.0 * s, &en, k.mute, 0.0);
    let list = data.range(st.sel, add_days(st.sel, 1));
    let mut ly = ty + 60.0 * s;
    let lines = ((c.y + c.h - 12.0 * s - ly) / (24.0 * s)).floor().max(1.0) as usize;
    if list.is_empty() {
        put(cv, &f.regular, 14.0 * s, c.x + pad, ly, "Nothing planned.", k.faint, 0.0);
    }
    let show = if list.len() > lines { lines - 1 } else { lines };
    for (i, e) in list.iter().take(show).enumerate() {
        let r = R { x: c.x + pad - 6.0 * s, y: ly - 17.0 * s, w: c.w - 2.0 * pad + 12.0 * s, h: 23.0 * s };
        let hit = match &e.note {
            Some(n) => Hit::Note(n.clone()),
            None => Hit::Item(i),
        };
        if st.live && st.hover.as_ref() == Some(&hit) && e.note.is_some() {
            cv.round_rect(r.x, r.y, r.w, r.h, 5.0 * s, k.wash);
        }
        if st.live {
            hits.areas.push((r, hit));
        }
        let time = when_label(e, st.sel);
        let tf = if time.chars().any(|ch| ch as u32 > 0x2E80) { f.serif(&time) } else { &f.regular };
        put(cv, tf, 13.0 * s, c.x + pad, ly, &time, k.mute, 0.0);
        entry_line(cv, k, f, s, e, c.x + pad + 78.0 * s, ly, c.x + c.w - pad, 15.0 * s, false);
        ly += 24.0 * s;
    }
    if list.len() > show {
        put(cv, &f.regular, 13.0 * s, c.x + pad + 94.0 * s, ly, &format!("+{} more", list.len() - show), k.mute, 0.0);
    }
}

/* ---------------- the whole wallpaper ---------------- */

pub fn wallpaper(w: u32, h: u32, dark: bool, f: &Fonts, data: &mut Data, week_start: u32, now: i64) -> Canvas {
    let lay = Layout::new(w, h);
    let k = ink(dark);
    let mut cv = Canvas::new(w, h, k.paper);
    background(&mut cv, &lay, &k);
    agenda(&mut cv, &lay, &k, f, data, now);
    let t = local(now);
    let st = CardState {
        tab: Tab::Day,
        day: day_start(now),
        tab_fade: None,
        rip: None,
        month: (t.year(), t.month()),
        sel: day_start(now),
        hover: None,
        slide: None,
        glide: None,
        week_start,
        live: false,
    };
    desk(&mut cv, &lay, &k, f, data, &st, now);
    cv
}

/// Just the paper (grain + waves) for a screen rectangle: drawn once, reused under every frame.
pub fn paper_canvas(lay: &Layout, r: R, dark: bool) -> Canvas {
    let k = ink(dark);
    let mut cv = Canvas::region(r.x as i32, r.y as i32, r.w as u32, r.h as u32, k.paper);
    background(&mut cv, lay, &k);
    cv
}

/// The calendar drawn over a ready-made paper canvas.
pub fn desk_on(bg: &Canvas, lay: &Layout, dark: bool, f: &Fonts, data: &mut Data, st: &CardState, now: i64) -> (Canvas, Hits) {
    let k = ink(dark);
    let mut cv = bg.clone();
    let hits = desk(&mut cv, lay, &k, f, data, st, now);
    (cv, hits)
}

/// The parts of the Month view that slide when the month changes: the title line and the grid.
pub fn month_regions(lay: &Layout) -> [R; 2] {
    let (c, s) = (lay.body, lay.s);
    [R { x: c.x + 2.0, y: c.y + 14.0 * s, w: c.w - 4.0, h: 62.0 * s }, R { x: c.x + 2.0, y: c.y + 120.0 * s, w: c.w - 4.0, h: 360.0 * s }]
}

/// The sheet colour (the Month view's flat card).
pub fn sheet_color(dark: bool) -> Rgb {
    ink(dark).sheet
}

/// The live calendar's pixels for the screen rectangle `r` (its window), same paper as the wallpaper.
#[allow(dead_code)] // used by the wallpaper tests
pub fn desk_canvas(lay: &Layout, r: R, dark: bool, f: &Fonts, data: &mut Data, st: &CardState, now: i64) -> (Canvas, Hits) {
    let k = ink(dark);
    let mut cv = Canvas::region(r.x as i32, r.y as i32, r.w as u32, r.h as u32, k.paper);
    background(&mut cv, lay, &k);
    let hits = desk(&mut cv, lay, &k, f, data, st, now);
    (cv, hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_words() {
        assert_eq!(kanji_num(8), "八");
        assert_eq!(kanji_num(12), "十二");
        assert_eq!(kanji_num(20), "二十");
        assert_eq!(kanji_num(31), "三十一");
        assert_eq!(reiwa(2026), "令和八年");
        assert_eq!(reiwa(2019), "令和元年");
        let d = |m, dd| NaiveDate::from_ymd_opt(2026, m, dd).unwrap();
        assert_eq!(solar_term(d(12, 22)), Some("冬至"));
        assert_eq!(solar_term(d(2, 4)), Some("立春"));
        assert_eq!(solar_term(d(4, 5)), Some("清明"));
        assert_eq!(solar_term(d(12, 18)), None);
        assert_eq!(next_term(d(12, 18), 20), Some((d(12, 22), "冬至")));
        let l = lunar(d(12, 18)).unwrap();
        assert_eq!((l.month.as_str(), l.day.as_str(), l.year.as_str()), ("冬月", "初十", "丙午 · 馬年"));
        let ny = lunar(NaiveDate::from_ymd_opt(2027, 2, 6).unwrap()).unwrap();
        assert_eq!((ny.month.as_str(), ny.day_n), ("正月", 1), "Lunar New Year 2027");
    }

    #[test]
    fn layout_is_centred() {
        for (w, h) in [(1920, 1080), (2560, 1440), (3440, 1440), (1366, 768)] {
            let l = Layout::new(w, h);
            let left = l.agenda.x;
            let right = w as f32 - (l.main.x + l.main.w);
            assert!(l.rip_window().y + l.rip_window().h <= h as f32 + 1.0);
            assert!((left - right).abs() <= 1.0, "{w}x{h}: {left} vs {right}");
            assert!(l.card_window().x >= 0.0 && l.card_window().x + l.card_window().w <= w as f32);
        }
    }
}
