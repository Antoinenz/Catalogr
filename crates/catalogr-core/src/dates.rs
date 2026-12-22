//! Dates in a history. They are often only known to the month or the year.
use jiff::{ToSpan, civil::Date};

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn today() -> String {
    now().to_string()
}

fn now() -> Date {
    jiff::Zoned::now().date()
}

/// This moment on this computer, such as `2026-12-22T21:05:00`.
pub fn now_stamp() -> String {
    jiff::Zoned::now().strftime("%Y-%m-%dT%H:%M:%S").to_string()
}

/// "21:05" for a moment today, and "21:05 on 14 Dec" for an earlier one.
pub fn stamp_text(stamp: &str) -> String {
    stamp_on(stamp, now())
}

fn stamp_on(stamp: &str, now: Date) -> String {
    let Some((date, time)) = stamp.split_once('T') else { return stamp.into() };
    let time = time.get(..5).unwrap_or(time);
    if date == now.to_string() { time.into() } else { format!("{time} on {}", text_on(date, now)) }
}

/// The day of a file's date, which is in seconds since 1970.
pub fn seconds_text(seconds: i64) -> String {
    let day = jiff::Timestamp::from_second(seconds).ok().map(|time| time.to_zoned(jiff::tz::TimeZone::system()).date());
    day.map(|day| text_on(&day.to_string(), now())).unwrap_or_default()
}

/// "Today", "14 Dec", "14 Dec 2025", "Aug", "Aug 2025" or "2024".
pub fn date_text(date: &str) -> String {
    text_on(date, now())
}

fn text_on(date: &str, now: Date) -> String {
    let mut parts = date.split('-').map(|part| part.parse::<i16>().ok());
    let (Some(Some(year)), month, day) = (parts.next(), parts.next().flatten(), parts.next().flatten()) else { return date.into() };
    let month = month.and_then(|m| MONTHS.get((m - 1) as usize));
    let ended = if year == now.year() { String::new() } else { format!(" {year}") };
    match (month, day) {
        _ if date == now.to_string() => "Today".into(),
        (Some(month), Some(day)) => format!("{day} {month}{ended}"),
        (Some(month), None) => format!("{month}{ended}"),
        _ => year.to_string(),
    }
}

/// Reads what [`date_text`] writes and a few other ways people write dates. Days come before months,
/// and a day without a year is the last time it was that day.
pub fn parse_date(text: &str) -> Option<String> {
    parse_on(text, now())
}

fn parse_on(text: &str, now: Date) -> Option<String> {
    let text = text.trim().to_lowercase();
    match &*text {
        "today" => return Some(now.to_string()),
        "yesterday" => return Some(now.checked_sub(1.day()).ok()?.to_string()),
        _ => {}
    }
    let parts: Vec<&str> = text.split([' ', '/', '-', '.', ',']).filter(|part| !part.is_empty()).collect();
    let number = |part: &str| part.parse::<i16>().ok();
    let month = |part: &str| match number(part) {
        Some(n) => Some(n),
        None if part.len() < 3 => None,
        None => MONTHS.iter().position(|m| part.starts_with(&m.to_lowercase())).map(|at| at as i16 + 1),
    };
    let year = |part: &str| number(part).filter(|_| part.len() == 4);
    let day = |y: i16, m: i16, d: i16| Date::new(y, m.try_into().ok()?, d.try_into().ok()?).ok();
    let whole_month = |y: i16, m: i16| (1..=12).contains(&m).then(|| format!("{y}-{m:02}"));
    let found = match parts[..] {
        [y] if year(y).is_some() => y.to_string(),
        [m] if number(m).is_none() => {
            let m = month(m)?;
            whole_month(now.year() - (m > now.month().into()) as i16, m)?
        }
        [y, m] if year(y).is_some() => whole_month(year(y)?, month(m)?)?,
        [m, y] if year(y).is_some() => whole_month(year(y)?, month(m)?)?,
        [d, m] => {
            let (d, m) = (number(d)?, month(m)?);
            let this_year = day(now.year(), m, d);
            this_year.filter(|date| *date <= now).or_else(|| day(now.year() - 1, m, d))?.to_string()
        }
        [y, m, d] if year(y).is_some() => day(year(y)?, month(m)?, number(d)?)?.to_string(),
        [d, m, y] => day(year(y)?, month(m)?, number(d)?)?.to_string(),
        _ => return None,
    };
    // Nothing has happened to a drive in the future yet.
    (found <= now.to_string()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Date = jiff::civil::date(2026, 12, 21);

    #[test]
    fn dates_are_short() {
        for (date, text) in [
            ("2026-12-21", "Today"),
            ("2026-12-14", "14 Dec"),
            ("2025-12-14", "14 Dec 2025"),
            ("2026-08", "Aug"),
            ("2025-08", "Aug 2025"),
            ("2024", "2024"),
            ("last week", "last week"),
            ("2026-13", "2026"),
            ("2026-00-01", "2026"),
            ("", ""),
        ] {
            assert_eq!(text_on(date, NOW), text);
        }
    }

    #[test]
    fn dates_read_the_way_people_write_them() {
        for (text, date) in [
            ("today", "2026-12-21"),
            ("Yesterday", "2026-12-20"),
            ("14 Dec", "2026-12-14"),
            ("24 Dec", "2025-12-24"),
            ("29 Feb 2024", "2024-02-29"),
            ("14/12/2026", "2026-12-14"),
            ("3.10.2025", "2025-10-03"),
            ("2026-12-14", "2026-12-14"),
            ("August 2025", "2025-08"),
            ("2025-08", "2025-08"),
            ("Aug", "2026-08"),
            ("Dec", "2026-12"),
            ("2024", "2024"),
        ] {
            assert_eq!(parse_on(text, NOW).as_deref(), Some(date), "{text}");
        }
        for wrong in ["", "soon", "31 Feb", "2027", "14 Dec 2030", "14/14/2026", "99", "1 2 3 4", "é", "14 De"] {
            assert_eq!(parse_on(wrong, NOW), None, "{wrong}");
        }
    }

    #[test]
    fn what_is_written_can_be_read_back() {
        for date in ["2026-12-21", "2026-12-14", "2025-12-30", "2026-08", "2019-02", "2024"] {
            assert_eq!(parse_on(&text_on(date, NOW), NOW).as_deref(), Some(date));
        }
    }

    #[test]
    fn a_moment_is_its_time_and_the_day_if_it_isnt_today() {
        let now = Date::new(2026, 12, 22).unwrap();
        assert_eq!(stamp_on("2026-12-22T21:05:33", now), "21:05");
        assert_eq!(stamp_on("2026-12-14T08:00:00", now), "08:00 on 14 Dec");
        assert_eq!(stamp_on("nonsense", now), "nonsense");
    }
}
