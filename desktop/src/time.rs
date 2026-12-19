//! Due/repeat math and formatting (local time).

use crate::model::Repeat;
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, NaiveDateTime, TimeZone, Timelike};

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn local(ms: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms).earliest().unwrap_or_else(Local::now)
}

pub fn from_local(dt: NaiveDateTime) -> i64 {
    dt.and_local_timezone(Local).earliest().map(|d| d.timestamp_millis()).unwrap_or_else(now_ms)
}

/// One repeat step later, keeping the local wall-clock time.
pub fn step(t: i64, r: Repeat) -> Option<i64> {
    let d = local(t).naive_local();
    let n = match r {
        Repeat::None => return None,
        Repeat::Day => d.checked_add_days(Days::new(1)),
        Repeat::Week => d.checked_add_days(Days::new(7)),
        Repeat::Month => d.checked_add_months(Months::new(1)),
    }?;
    Some(from_local(n))
}

/// First occurrence strictly after `after`.
pub fn next_after(t: i64, r: Repeat, after: i64) -> i64 {
    let mut x = t;
    while x <= after {
        match step(x, r) {
            Some(n) if n > x => x = n,
            _ => return t,
        }
    }
    x
}

/// Most recent occurrence at or before `now` (or `t` itself if still in the future).
pub fn current_occurrence(t: i64, r: Repeat, now: i64) -> i64 {
    if r.is_none() || t > now {
        return t;
    }
    let mut x = t;
    while let Some(n) = step(x, r) {
        if n > now || n <= x {
            break;
        }
        x = n;
    }
    x
}

fn hm(d: &DateTime<Local>) -> String {
    d.format("%-I:%M %p").to_string()
}

/// When something is due ("Tomorrow 9:00 AM"), with a rough time of day ("Tomorrow morning") in place of the time.
pub fn fmt_due_slot(t: i64, slot: Option<&str>) -> String {
    let d = local(t);
    let today = Local::now().date_naive();
    let days = (d.date_naive() - today).num_days();
    let at = slot.map(str::to_string).unwrap_or_else(|| hm(&d));
    match days {
        0 => format!("Today {at}"),
        1 => format!("Tomorrow {at}"),
        -1 => format!("Yesterday {at}"),
        2..=6 => format!("{} {at}", d.format("%a")),
        _ => format!("{} {at}", d.format("%b %-d")),
    }
}

pub fn ago(t: i64) -> String {
    let s = (now_ms() - t) / 1000;
    match s {
        ..=59 => "just now".into(),
        60..=3599 => format!("{}m ago", s / 60),
        3600..=86399 => format!("{}h ago", s / 3600),
        _ => format!("{}d ago", s / 86400),
    }
}

fn at(day: NaiveDate, h: u32) -> i64 {
    from_local(day.and_hms_opt(h, 0, 0).unwrap())
}

pub fn presets() -> Vec<(String, i64)> {
    let now = now_ms();
    let today = Local::now().date_naive();
    let tomorrow = today + Days::new(1);
    let evening_today = at(today, 18);
    let (ev_label, evening) =
        if evening_today > now + 30 * 60_000 { ("This evening", evening_today) } else { ("Tomorrow evening", at(tomorrow, 18)) };
    let wd = today.weekday().num_days_from_monday() as u64; // Mon = 0
    let next_monday = today + Days::new(7 - wd);
    vec![
        ("In 1 hour".into(), ((now + 3_600_000) / 300_000 + 1) * 300_000),
        (ev_label.into(), evening),
        ("Tomorrow 9:00".into(), at(tomorrow, 9)),
        ("Next Monday".into(), at(next_monday, 9)),
    ]
}

/// Split a timestamp into the picker's (date, hour, minute).
pub fn parts(t: i64) -> (NaiveDate, u32, u32) {
    let d = local(t);
    (d.date_naive(), d.hour(), d.minute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_keep_wall_clock_time() {
        let t = from_local(NaiveDate::from_ymd_opt(2026, 1, 31).unwrap().and_hms_opt(9, 30, 0).unwrap());
        let m = local(step(t, Repeat::Month).unwrap());
        assert_eq!((m.month(), m.day(), m.hour(), m.minute()), (2, 28, 9, 30), "month clamps to end of Feb");
        let w = local(step(t, Repeat::Week).unwrap());
        assert_eq!((w.month(), w.day()), (2, 7));
        assert_eq!(step(t, Repeat::None), None);
    }

    #[test]
    fn next_and_current_occurrence() {
        let now = now_ms();
        let t = now - 3 * 86_400_000 - 1000; // 3 days + 1s ago, daily
        let next = next_after(t, Repeat::Day, now);
        assert!(next > now && next - now < 86_400_000);
        let cur = current_occurrence(t, Repeat::Day, now);
        assert!(cur <= now && now - cur < 86_400_000);
        assert_eq!(current_occurrence(now + 5000, Repeat::Day, now), now + 5000);
    }

    #[test]
    fn formatting() {
        let now = now_ms();
        assert!(fmt_due_slot(now, None).starts_with("Today "));
        assert!(fmt_due_slot(now + 86_400_000, Some("morning")).starts_with("Tomorrow morning"));
        assert_eq!(ago(now - 5000), "just now");
        assert_eq!(ago(now - 7_200_000), "2h ago");
        let p = presets();
        assert_eq!(p.len(), 4);
        assert!(p.iter().all(|(_, t)| *t > now));
    }
}
