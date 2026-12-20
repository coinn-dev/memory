//! Calendar styles from different traditions, for the desk card and the wallpaper. The page keeps the
//! same information (today's date, the month, what's on); the style changes the second calendar shown
//! with it, its colours, its weekly holy day and its main holy days. Same rules as the Android widget
//! (Tradition.java), so the two agree.
//!
//! Styles: east (農曆, the original), simple, christian, islamic, hebrew, hindu, buddhist.

use crate::wall::Rgb;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use icu_calendar::cal::{Buddhist, Hebrew, Hijri, Indian};
use icu_calendar::Date;
use std::sync::RwLock;

static STYLE: RwLock<String> = RwLock::new(String::new());

/// The chosen style (from Settings → Calendars → Calendar style, synced with the phone).
pub fn set(style: &str) {
    if let Ok(mut s) = STYLE.write() {
        *s = style.to_string();
    }
}
pub fn style() -> String {
    let s = STYLE.read().map(|s| s.clone()).unwrap_or_default();
    if STYLES.iter().any(|(id, _, _)| *id == s) { s } else { "east".into() }
}

pub const STYLES: [(&str, &str, &str); 7] = [
    ("east", "East Asian", "Lunar date and solar terms, in red"),
    ("simple", "Simple", "Just the date, week and day of the year"),
    ("christian", "Christian", "Liturgical seasons and colours, Easter and feasts"),
    ("islamic", "Islamic", "Hijri date (Umm al-Qura), Ramadan and Eids, Friday"),
    ("hebrew", "Hebrew", "Hebrew date, Shabbat and the festivals"),
    ("hindu", "Hindu", "Saka date, Sankranti"),
    ("buddhist", "Buddhist", "Buddhist Era and Uposatha moon days"),
];

pub struct Trad {
    pub band: Rgb,
    pub holy: Rgb,
    /// Day of week kept holy (0 = Sunday), if any.
    pub holy_dow: Option<u32>,
    pub title: String,
    pub sub: String,
    pub right: String,
    pub right_sub: String,
    pub line1: String,
    pub line2: String,
    pub day_a: String,
    pub day_b: String,
    /// "cross", "star8", "star6", "lotus", "wheel" or "".
    pub seal: &'static str,
    pub pattern: bool,
}

const EN_MONTH: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const EN_MON3: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const EN_DOW: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

const HIJRI_AR: [&str; 12] = ["محرم", "صفر", "ربيع الأول", "ربيع الآخر", "جمادى الأولى", "جمادى الآخرة", "رجب", "شعبان", "رمضان", "شوال", "ذو القعدة", "ذو الحجة"];
const HIJRI_EN: [&str; 12] = ["Muharram", "Safar", "Rabi al-Awwal", "Rabi al-Akhir", "Jumada al-Ula", "Jumada al-Akhirah", "Rajab", "Shaban", "Ramadan", "Shawwal", "Dhu al-Qadah", "Dhu al-Hijjah"];
const AR_DOW: [&str; 7] = ["الأحد", "الإثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت"];
const HE_DOW: [&str; 7] = ["יום ראשון", "יום שני", "יום שלישי", "יום רביעי", "יום חמישי", "יום שישי", "שבת"];
const SAKA_EN: [&str; 12] = ["Chaitra", "Vaishakha", "Jyeshtha", "Ashadha", "Shravana", "Bhadrapada", "Ashvin", "Kartika", "Agrahayana", "Pausha", "Magha", "Phalguna"];
const HI_DOW: [&str; 7] = ["Ravivar", "Somvar", "Mangalvar", "Budhvar", "Guruvar", "Shukravar", "Shanivar"];

fn iso(d: NaiveDate) -> Option<Date<icu_calendar::Iso>> {
    Date::try_new_iso(d.year(), d.month() as u8, d.day() as u8).ok()
}

/// Hijri (Umm al-Qura): (year, month 1..=12, day).
pub fn hijri(d: NaiveDate) -> Option<(i32, u8, u8)> {
    let h = iso(d)?.to_calendar(Hijri::new_umm_al_qura());
    Some((h.era_year().extended_year, h.month().ordinal, h.day_of_month().0))
}

/// Hebrew: (year, month code like "M04" or "M05L", day, leap year).
pub fn hebrew(d: NaiveDate) -> Option<(i32, String, u8, bool)> {
    let h = iso(d)?.to_calendar(Hebrew);
    let code = h.month().to_input().code().0.to_string();
    Some((h.era_year().extended_year, code, h.day_of_month().0, h.months_in_year() == 13))
}

/// Indian national calendar (Saka): (year, month 1..=12, day).
pub fn saka(d: NaiveDate) -> Option<(i32, u8, u8)> {
    let h = iso(d)?.to_calendar(Indian);
    Some((h.era_year().extended_year, h.month().ordinal, h.day_of_month().0))
}

fn hebrew_month(code: &str, leap: bool) -> (&'static str, &'static str) {
    match code {
        "M01" => ("תשרי", "Tishrei"),
        "M02" => ("חשוון", "Cheshvan"),
        "M03" => ("כסלו", "Kislev"),
        "M04" => ("טבת", "Tevet"),
        "M05" => ("שבט", "Shevat"),
        "M05L" => ("אדר א׳", "Adar I"),
        "M06" => if leap { ("אדר ב׳", "Adar II") } else { ("אדר", "Adar") },
        "M07" => ("ניסן", "Nisan"),
        "M08" => ("אייר", "Iyar"),
        "M09" => ("סיוון", "Sivan"),
        "M10" => ("תמוז", "Tammuz"),
        "M11" => ("אב", "Av"),
        _ => ("אלול", "Elul"),
    }
}

/// Hebrew numerals: 15 = ט״ו, 787 = תשפ״ז.
pub fn gematria(n: u32) -> String {
    let ones = ["", "א", "ב", "ג", "ד", "ה", "ו", "ז", "ח", "ט"];
    let tens = ["", "י", "כ", "ל", "מ", "נ", "ס", "ע", "פ", "צ"];
    let hundreds = ["", "ק", "ר", "ש", "ת", "תק", "תר", "תש", "תת", "תתק"];
    let mut s = hundreds[((n / 100) % 10) as usize].to_string();
    let r = n % 100;
    match r {
        15 => s.push_str("טו"),
        16 => s.push_str("טז"),
        _ => {
            s.push_str(tens[(r / 10) as usize]);
            s.push_str(ones[(r % 10) as usize]);
        }
    }
    let ch: Vec<char> = s.chars().collect();
    if ch.len() == 1 {
        format!("{s}׳")
    } else {
        let (a, b) = ch.split_at(ch.len() - 1);
        format!("{}״{}", a.iter().collect::<String>(), b[0])
    }
}

fn digits(n: i64, zero: char) -> String {
    n.to_string().chars().map(|c| char::from_u32(zero as u32 + (c as u32 - '0' as u32)).unwrap_or(c)).collect()
}
pub fn arabic_digits(n: i64) -> String {
    digits(n, '٠')
}

fn hijri_feast(m: u8, d: u8) -> Option<&'static str> {
    match (m, d) {
        (1, 1) => Some("Islamic New Year"),
        (9, 1) => Some("Ramadan begins"),
        (10, 1) => Some("Eid al-Fitr"),
        (12, 9) => Some("Day of Arafah"),
        (12, 10) => Some("Eid al-Adha"),
        _ => None,
    }
}

fn hebrew_feast(code: &str, d: u8) -> Option<&'static str> {
    match (code, d) {
        ("M01", 1) | ("M01", 2) => Some("Rosh Hashanah"),
        ("M01", 10) => Some("Yom Kippur"),
        ("M01", 15) => Some("Sukkot"),
        ("M01", 22) => Some("Shemini Atzeret"),
        ("M03", 25) => Some("Hanukkah"),
        ("M05", 15) => Some("Tu BiShvat"),
        ("M06", 14) => Some("Purim"),
        ("M07", 15) => Some("Passover"),
        ("M09", 6) => Some("Shavuot"),
        _ => None,
    }
}

fn hindu_feast(d: NaiveDate) -> Option<&'static str> {
    if d.month() == 1 && d.day() == 14 {
        return Some("Makar Sankranti");
    }
    match saka(d) {
        Some((_, 1, 1)) => Some("Saka New Year"),
        _ => None,
    }
}

/// Easter Sunday (Western, Gregorian).
pub fn easter(y: i32) -> NaiveDate {
    let (a, b, c) = (y % 19, y / 100, y % 100);
    let (d, e, f) = (b / 4, b % 4, (b + 8) / 25);
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(y, month as u32, day as u32).unwrap_or_default()
}

fn advent_start(y: i32) -> NaiveDate {
    let mut d = NaiveDate::from_ymd_opt(y, 12, 24).unwrap_or_default();
    while d.weekday() != Weekday::Sun {
        d -= Duration::days(1);
    }
    d - Duration::days(21)
}

/// (season, band colour, longer description).
fn season(d: NaiveDate) -> (&'static str, Rgb, String) {
    let y = d.year();
    let e = easter(y);
    let (ash, pentecost, advent) = (e - Duration::days(46), e + Duration::days(49), advent_start(y));
    let christmas = NaiveDate::from_ymd_opt(y, 12, 25).unwrap_or_default();
    let mut bap = NaiveDate::from_ymd_opt(y, 1, 7).unwrap_or_default();
    while bap.weekday() != Weekday::Sun {
        bap += Duration::days(1);
    }
    let (violet, gold, green, red) = (Rgb(90, 61, 120), Rgb(142, 107, 34), Rgb(61, 106, 74), Rgb(158, 42, 34));
    if d >= christmas || d <= bap {
        return ("Christmas", gold, "Christmastide".into());
    }
    if d >= advent {
        return ("Advent", violet, format!("Week {} of Advent", (d - advent).num_days() / 7 + 1));
    }
    if d == pentecost {
        return ("Pentecost", red, "Pentecost".into());
    }
    if d >= e && d < pentecost {
        return ("Easter", gold, format!("Week {} of Easter", (d - e).num_days() / 7 + 1));
    }
    if d == e - Duration::days(2) {
        return ("Good Friday", red, "Good Friday".into());
    }
    if d >= ash && d < e {
        if d >= e - Duration::days(7) {
            return ("Holy Week", violet, "Holy Week".into());
        }
        return ("Lent", violet, format!("Week {} of Lent", ((d - ash).num_days() - 4).max(0) / 7 + 1));
    }
    ("Ordinary Time", green, "Ordinary Time".into())
}

fn lectionary(d: NaiveDate) -> &'static str {
    let end = if d >= advent_start(d.year()) { d.year() + 1 } else { d.year() };
    ["C", "A", "B"][end.rem_euclid(3) as usize]
}

fn feast(d: NaiveDate) -> Option<&'static str> {
    let e = easter(d.year());
    match (d.month(), d.day()) {
        (12, 25) => return Some("Christmas Day"),
        (1, 6) => return Some("Epiphany"),
        (11, 1) => return Some("All Saints"),
        _ => {}
    }
    let off = (d - e).num_days();
    match off {
        -46 => Some("Ash Wednesday"),
        -7 => Some("Palm Sunday"),
        -2 => Some("Good Friday"),
        0 => Some("Easter Sunday"),
        39 => Some("Ascension"),
        49 => Some("Pentecost"),
        _ if d == advent_start(d.year()) => Some("Advent Sunday"),
        _ => None,
    }
}

/* moon */

const SYNODIC: f64 = 29.530588853;

fn age(ms: i64) -> f64 {
    ((ms - 947_182_440_000) as f64 / 86_400_000.0).rem_euclid(SYNODIC)
}

fn midnight_ms(d: NaiveDate) -> i64 {
    crate::time::from_local(d.and_hms_opt(0, 0, 0).unwrap_or_default())
}

/// The moon phase that falls on this local day.
pub fn moon_phase(d: NaiveDate) -> Option<&'static str> {
    let a0 = age(midnight_ms(d));
    let a1 = a0 + (midnight_ms(d + Duration::days(1)) - midnight_ms(d)) as f64 / 86_400_000.0;
    let names = ["New moon", "First quarter", "Full moon", "Last quarter"];
    (0..=4).find(|i| {
        let t = *i as f64 * SYNODIC / 4.0;
        t >= a0 && t < a1
    }).map(|i| names[i % 4])
}

fn moon_age(ms: i64) -> String {
    let a = age(ms);
    format!("{} · day {}", if a < SYNODIC / 2.0 { "Waxing moon" } else { "Waning moon" }, a.floor() as i64 + 1)
}

/// "Easter Sunday · 4 Apr": the next day after `d` (within ~a year) with a label.
fn next_by(d: NaiveDate, rule: impl Fn(NaiveDate) -> Option<String>) -> String {
    (1..=400).map(|i| d + Duration::days(i)).find_map(|x| rule(x).map(|s| format!("{s} · {} {}", x.day(), EN_MON3[x.month0() as usize]))).unwrap_or_default()
}

/// The style for `id` on day `d` (`now` = the moment, for the moon's age). None = east (drawn as before).
pub fn of(id: &str, d: NaiveDate, now: i64, red: Rgb) -> Option<Trad> {
    let m = d.month0() as usize;
    let dow = d.weekday().num_days_from_sunday() as usize;
    let mut t = Trad {
        band: red,
        holy: red,
        holy_dow: Some(0),
        title: EN_MONTH[m].into(),
        sub: String::new(),
        right: String::new(),
        right_sub: String::new(),
        line1: String::new(),
        line2: String::new(),
        day_a: EN_DOW[dow].into(),
        day_b: String::new(),
        seal: "",
        pattern: false,
    };
    match id {
        "simple" => {
            t.band = Rgb(46, 42, 38);
            t.holy = red;
            t.sub = d.year().to_string();
            t.line1 = format!("Week {}", d.iso_week().week());
            let len = if NaiveDate::from_ymd_opt(d.year(), 12, 31).map(|x| x.ordinal()) == Some(366) { 366 } else { 365 };
            t.line2 = format!("Day {} of {len}", d.ordinal());
        }
        "christian" => {
            let (name, col, long) = season(d);
            t.band = col;
            t.holy = col;
            t.sub = name.into();
            t.right = format!("AD {}", d.year());
            t.right_sub = format!("Sunday cycle {}", lectionary(d));
            let f = feast(d);
            t.day_b = f.unwrap_or(name).into();
            t.line1 = f.map(String::from).unwrap_or(long);
            t.line2 = next_by(d, |x| feast(x).map(String::from));
            t.seal = "cross";
        }
        "islamic" => {
            let (hy, hm, hd) = hijri(d)?;
            let i = (hm as usize).saturating_sub(1).min(11);
            t.band = Rgb(30, 91, 70);
            t.holy = t.band;
            t.holy_dow = Some(5);
            t.title = HIJRI_AR[i].into();
            t.sub = format!("{} · {}", HIJRI_EN[i], EN_MONTH[m]);
            t.right = format!("{} هـ", arabic_digits(hy as i64));
            t.right_sub = format!("AH {hy}");
            t.day_a = AR_DOW[dow].into();
            t.day_b = EN_DOW[dow].into();
            t.line1 = format!("{} {} {}", arabic_digits(hd as i64), HIJRI_AR[i], arabic_digits(hy as i64));
            t.line2 = hijri_feast(hm, hd).map(String::from).unwrap_or_else(|| next_by(d, |x| hijri(x).and_then(|(_, m, d)| hijri_feast(m, d)).map(String::from)));
            t.seal = "star8";
            t.pattern = true;
        }
        "hebrew" => {
            let (hy, code, hd, leap) = hebrew(d)?;
            let (he, en) = hebrew_month(&code, leap);
            t.band = Rgb(35, 64, 110);
            t.holy = t.band;
            t.holy_dow = Some(6);
            t.title = he.into();
            t.sub = format!("{en} · {}", EN_MONTH[m]);
            t.right = gematria((hy % 1000) as u32);
            t.right_sub = hy.to_string();
            t.day_a = HE_DOW[dow].into();
            t.day_b = if dow == 6 { "Shabbat".into() } else { EN_DOW[dow].into() };
            t.line1 = format!("{} {he} {hy}", gematria(hd as u32));
            t.line2 = hebrew_feast(&code, hd).map(String::from).unwrap_or_else(|| next_by(d, |x| hebrew(x).and_then(|(_, c, d, _)| hebrew_feast(&c, d)).map(String::from)));
            t.seal = "star6";
        }
        "hindu" => {
            let (sy, sm, sd) = saka(d)?;
            let i = (sm as usize).saturating_sub(1).min(11);
            t.band = Rgb(184, 86, 29);
            t.holy = Rgb(140, 63, 20);
            t.title = SAKA_EN[i].into();
            t.sub = EN_MONTH[m].into();
            t.right = format!("Saka {sy}");
            t.right_sub = "Indian national calendar".into();
            t.day_a = HI_DOW[dow].into();
            t.day_b = EN_DOW[dow].into();
            t.line1 = format!("{sd} {} {sy}", SAKA_EN[i]);
            t.line2 = hindu_feast(d).map(String::from).unwrap_or_else(|| "Festivals follow your local panchang".into());
            t.seal = "lotus";
        }
        "buddhist" => {
            let be = iso(d)?.to_calendar(Buddhist).era_year().year;
            let phase = moon_phase(d);
            t.band = Rgb(123, 45, 38);
            t.holy = t.band;
            t.holy_dow = None;
            t.sub = moon_age(now);
            t.right = format!("BE {be}");
            t.right_sub = "Buddhist Era".into();
            t.day_b = if phase.is_some() { "Uposatha".into() } else { String::new() };
            t.line1 = phase.map(|p| format!("{p} · Uposatha")).unwrap_or_else(|| moon_age(now));
            t.line2 = next_by(d, |x| moon_phase(x).filter(|p| p.starts_with("Full") || p.starts_with("New")).map(|p| format!("{p} · Uposatha")));
            t.seal = "wheel";
        }
        _ => return None,
    }
    Some(t)
}

/// Small label under a day number on the month card, and whether it's a holy day.
pub fn cell(id: &str, d: NaiveDate) -> Option<(String, bool)> {
    let short = |f: &str| -> String {
        match f {
            "Christmas Day" => "Christmas",
            "Ash Wednesday" => "Ash Wed",
            "Easter Sunday" => "Easter",
            "Advent Sunday" => "Advent",
            "Islamic New Year" | "Saka New Year" => "New Year",
            "Ramadan begins" => "Ramadan",
            "Day of Arafah" => "Arafah",
            "Rosh Hashanah" => "Rosh Hash.",
            "Shemini Atzeret" => "Shemini",
            "Makar Sankranti" => "Sankranti",
            x => x,
        }
        .to_string()
    };
    match id {
        "christian" => feast(d).map(|f| (short(f), true)),
        "islamic" => {
            let (_, m, day) = hijri(d)?;
            if let Some(f) = hijri_feast(m, day) {
                return Some((short(f), true));
            }
            Some((if day == 1 { HIJRI_AR[(m as usize).saturating_sub(1).min(11)].to_string() } else { arabic_digits(day as i64) }, false))
        }
        "hebrew" => {
            let (_, code, day, leap) = hebrew(d)?;
            if let Some(f) = hebrew_feast(&code, day) {
                return Some((short(f), true));
            }
            Some((if day == 1 { hebrew_month(&code, leap).0.to_string() } else { gematria(day as u32) }, false))
        }
        "hindu" => {
            if let Some(f) = hindu_feast(d) {
                return Some((short(f), true));
            }
            let (_, m, day) = saka(d)?;
            Some((if day == 1 { SAKA_EN[(m as usize).saturating_sub(1).min(11)].to_string() } else { day.to_string() }, false))
        }
        "buddhist" => moon_phase(d).map(|p| {
            let g = if p.starts_with("Full") { "○" } else if p.starts_with("New") { "●" } else if p.starts_with("First") { "◐" } else { "◑" };
            (g.to_string(), p.starts_with("Full") || p.starts_with("New"))
        }),
        _ => None,
    }
}

/* ---------- right-to-left text for a renderer without shaping ---------- */

fn is_rtl(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

pub fn has_rtl(s: &str) -> bool {
    s.chars().any(is_rtl)
}

/// Arabic letter → (isolated, final, initial, medial); initial/medial 0 = joins to the right only.
fn forms(c: char) -> Option<[u32; 4]> {
    let f = |i: u32, d: bool| if d { [i, i + 1, i + 2, i + 3] } else { [i, i + 1, 0, 0] };
    Some(match c {
        'ء' => [0xFE80, 0xFE80, 0, 0],
        'آ' => f(0xFE81, false),
        'أ' => f(0xFE83, false),
        'ؤ' => f(0xFE85, false),
        'إ' => f(0xFE87, false),
        'ئ' => f(0xFE89, true),
        'ا' => f(0xFE8D, false),
        'ب' => f(0xFE8F, true),
        'ة' => f(0xFE93, false),
        'ت' => f(0xFE95, true),
        'ث' => f(0xFE99, true),
        'ج' => f(0xFE9D, true),
        'ح' => f(0xFEA1, true),
        'خ' => f(0xFEA5, true),
        'د' => f(0xFEA9, false),
        'ذ' => f(0xFEAB, false),
        'ر' => f(0xFEAD, false),
        'ز' => f(0xFEAF, false),
        'س' => f(0xFEB1, true),
        'ش' => f(0xFEB5, true),
        'ص' => f(0xFEB9, true),
        'ض' => f(0xFEBD, true),
        'ط' => f(0xFEC1, true),
        'ظ' => f(0xFEC5, true),
        'ع' => f(0xFEC9, true),
        'غ' => f(0xFECD, true),
        'ف' => f(0xFED1, true),
        'ق' => f(0xFED5, true),
        'ك' => f(0xFED9, true),
        'ل' => f(0xFEDD, true),
        'م' => f(0xFEE1, true),
        'ن' => f(0xFEE5, true),
        'ه' => f(0xFEE9, true),
        'و' => f(0xFEED, false),
        'ى' => f(0xFEEF, false),
        'ي' => f(0xFEF1, true),
        _ => return None,
    })
}

/// Joins Arabic letters into their connected forms (and lam-alef ligatures).
fn join_arabic(s: &str) -> String {
    let ch: Vec<char> = s.chars().collect();
    let joins_left = |c: char| c == 'ـ' || forms(c).is_some_and(|f| f[2] != 0);
    let accepts = |c: char| c == 'ـ' || forms(c).is_some_and(|f| f[1] != f[0] || f[2] != 0);
    let mut out = String::new();
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        let prev = i.checked_sub(1).map(|j| ch[j]);
        let jp = prev.is_some_and(joins_left);
        if c == 'ل' {
            let lig = match ch.get(i + 1) {
                Some('ا') => Some((0xFEFB, 0xFEFC)),
                Some('أ') => Some((0xFEF7, 0xFEF8)),
                Some('إ') => Some((0xFEF9, 0xFEFA)),
                Some('آ') => Some((0xFEF5, 0xFEF6)),
                _ => None,
            };
            if let Some((iso, fin)) = lig {
                out.push(char::from_u32(if jp { fin } else { iso }).unwrap_or(c));
                i += 2;
                continue;
            }
        }
        match forms(c) {
            Some(f) => {
                let jn = f[2] != 0 && ch.get(i + 1).is_some_and(|&n| accepts(n));
                let code = match (jp, jn) {
                    (true, true) => f[3],
                    (true, false) => f[1],
                    (false, true) => f[2],
                    _ => f[0],
                };
                out.push(char::from_u32(code).unwrap_or(c));
            }
            None => out.push(c),
        }
        i += 1;
    }
    out
}

/// Text in left-to-right drawing order for a right-to-left paragraph: Arabic joined, runs of digits
/// and Latin kept as they are, everything else reversed.
pub fn visual(s: &str) -> String {
    if !has_rtl(s) {
        return s.to_string();
    }
    let joined = join_arabic(s);
    let ltr = |c: char| c.is_ascii_alphanumeric() || ('٠'..='٩').contains(&c) || c == '.';
    let mut runs: Vec<(bool, String)> = vec![];
    for c in joined.chars() {
        let l = ltr(c);
        match runs.last_mut() {
            Some((k, r)) if *k == l => r.push(c),
            _ => runs.push((l, c.to_string())),
        }
    }
    runs.iter().rev().map(|(l, r)| if *l { r.clone() } else { r.chars().rev().collect() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_agree_with_the_widget() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        assert_eq!(hijri(d), Some((1448, 7, 9)));
        let (hy, code, hd, _) = hebrew(d).unwrap();
        assert_eq!((hy, code.as_str(), hd), (5787, "M04", 8));
        assert_eq!(saka(d), Some((1948, 9, 27)));
        assert_eq!(easter(2027), NaiveDate::from_ymd_opt(2027, 3, 28).unwrap());
        assert_eq!(lectionary(d), "B");
        assert_eq!(gematria(787), "תשפ״ז");
        assert_eq!(gematria(15), "ט״ו");
        assert_eq!(moon_phase(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()), Some("Full moon"));
        assert_eq!(of("christian", d, 0, Rgb(0, 0, 0)).unwrap().line2, "Christmas Day · 25 Dec");
    }

    #[test]
    fn arabic_joins_and_reverses() {
        // رجب: initial ra? no, ra only joins right: isolated ر, then initial ج, final ب; drawn right to left
        let v = visual("رجب");
        assert_eq!(v.chars().count(), 3);
        assert_eq!(v.chars().next(), Some('\u{FE90}')); // final ب drawn first (leftmost)
        assert!(visual("١٤٤٨ هـ").starts_with('ـ') || visual("١٤٤٨ هـ").contains("١٤٤٨"));
        assert_eq!(visual("abc"), "abc");
    }
}
