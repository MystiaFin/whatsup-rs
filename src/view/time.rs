use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeZone};

fn local(seconds: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(seconds, 0).single()
}

pub fn day_of(seconds: i64) -> NaiveDate {
    local(seconds)
        .map(|time| time.date_naive())
        .unwrap_or_default()
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn clock(seconds: i64) -> String {
    local(seconds)
        .map(|time| format_clock(time.naive_local()))
        .unwrap_or_default()
}

// the day and the time, for lists of what happened when
pub fn full_label(seconds: i64) -> String {
    let day = day_label(day_of(seconds), today());

    format!("{day} at {}", clock(seconds))
}

// Clock time for today, the day for anything older.
pub fn list_label(seconds: i64) -> String {
    local(seconds)
        .map(|time| format_for_list(time.naive_local(), today()))
        .unwrap_or_default()
}

fn format_clock(time: NaiveDateTime) -> String {
    time.format("%-I:%M %p").to_string()
}

fn format_for_list(time: NaiveDateTime, today: NaiveDate) -> String {
    if time.date() == today {
        return format_clock(time);
    }

    day_label(time.date(), today)
}

pub fn day_label(day: NaiveDate, today: NaiveDate) -> String {
    match (today - day).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        // a full week ago has the same name as today
        2..=6 => day.format("%A").to_string(),
        _ => day.format("%d/%m/%Y").to_string(),
    }
}

// above what was sent in the same month
pub fn month_label(day: NaiveDate, today: NaiveDate) -> String {
    if day.year() != today.year() {
        return day.format("%B %Y").to_string();
    }

    if day.month() == today.month() {
        return String::from("This month");
    }

    day.format("%B").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, day).unwrap()
    }

    #[test]
    fn date_chips_name_the_last_week() {
        let today = day(20);

        assert_eq!(day_label(day(20), today), "Today");
        assert_eq!(day_label(day(19), today), "Yesterday");
        assert_eq!(day_label(day(18), today), "Wednesday");
        assert_eq!(day_label(day(14), today), "Saturday");
        assert_eq!(day_label(day(13), today), "13/03/2026");
        assert_eq!(month_label(day(1), today), "This month");
        assert_eq!(month_label(day(1), today + chrono::Days::new(30)), "March");
        assert_eq!(month_label(day(1), today + chrono::Days::new(300)), "March 2026");
        assert_eq!(day_label(day(21), today), "21/03/2026");
    }

    #[test]
    fn list_shows_the_clock_only_for_today() {
        let today = day(20);
        let at = |date: NaiveDate, hour| date.and_hms_opt(hour, 5, 0).unwrap();

        assert_eq!(format_for_list(at(day(20), 0), today), "12:05 AM");
        assert_eq!(format_for_list(at(day(20), 13), today), "1:05 PM");
        assert_eq!(format_for_list(at(day(19), 23), today), "Yesterday");
        assert_eq!(format_for_list(at(day(16), 9), today), "Monday");
        assert_eq!(format_for_list(at(day(1), 9), today), "01/03/2026");
    }
}
