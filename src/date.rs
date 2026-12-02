use std::sync::{Arc, LazyLock};

use laravel::str::Str;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::tz::TimeZone;
use laravel::time::{ToSpan, Weekday, ZonedDateTime};

use crate::translations::translations;

static TRANSLATIONS: LazyLock<serde_json::Value> = LazyLock::new(translations);

type Bounds = (Option<ZonedDateTime>, Option<ZonedDateTime>);
type CustomRange = Arc<dyn Fn(&ZonedDateTime) -> Bounds + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltIn {
    Today,
    Upcoming,
    Past,
    ThisWeek,
    LastWeek,
    NextWeek,
    ThisMonth,
    LastMonth,
    NextMonth,
    ThisYear,
}

#[derive(Clone)]
enum Range {
    BuiltIn(BuiltIn),
    Custom(CustomRange),
}

#[derive(Clone)]
#[must_use]
pub struct DateRangePreset {
    pub(crate) key: String,
    label: Option<String>,
    range: Range,
}

impl DateRangePreset {
    fn built_in(key: &str, built_in: BuiltIn) -> Self {
        Self {
            key: key.to_owned(),
            label: None,
            range: Range::BuiltIn(built_in),
        }
    }

    pub fn today() -> Self {
        Self::built_in("today", BuiltIn::Today)
    }

    pub fn upcoming() -> Self {
        Self::built_in("upcoming", BuiltIn::Upcoming)
    }

    pub fn past() -> Self {
        Self::built_in("past", BuiltIn::Past)
    }

    pub fn this_week() -> Self {
        Self::built_in("this_week", BuiltIn::ThisWeek)
    }

    pub fn last_week() -> Self {
        Self::built_in("last_week", BuiltIn::LastWeek)
    }

    pub fn next_week() -> Self {
        Self::built_in("next_week", BuiltIn::NextWeek)
    }

    pub fn this_month() -> Self {
        Self::built_in("this_month", BuiltIn::ThisMonth)
    }

    pub fn last_month() -> Self {
        Self::built_in("last_month", BuiltIn::LastMonth)
    }

    pub fn next_month() -> Self {
        Self::built_in("next_month", BuiltIn::NextMonth)
    }

    pub fn this_year() -> Self {
        Self::built_in("this_year", BuiltIn::ThisYear)
    }

    pub fn custom(
        key: impl Into<String>,
        range: impl Fn(&ZonedDateTime) -> Bounds + Send + Sync + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            label: None,
            range: Range::Custom(Arc::new(range)),
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub(crate) fn has_valid_key(&self) -> bool {
        !self.key.is_empty() && !self.key.contains("..")
    }

    pub(crate) fn display_label(&self) -> String {
        if let Some(label) = &self.label {
            return label.clone();
        }

        match self.range {
            Range::BuiltIn(_) => TRANSLATIONS["date_presets"][&self.key]
                .as_str()
                .map_or_else(|| self.key.headline(), str::to_owned),
            Range::Custom(_) => self.key.headline(),
        }
    }

    pub(crate) fn range(&self, now: &ZonedDateTime, week_start: Weekday) -> Bounds {
        match &self.range {
            Range::BuiltIn(built_in) => built_in_range(*built_in, now, week_start),
            Range::Custom(range) => range(now),
        }
    }
}

fn built_in_range(built_in: BuiltIn, now: &ZonedDateTime, week_start: Weekday) -> Bounds {
    let time_zone = now.time_zone();
    let today = start_of_day(now.date(), time_zone);
    let week = now
        .date()
        .checked_sub(i64::from(now.weekday().since(week_start)).days())
        .ok()
        .and_then(|first_day| start_of_day(first_day, time_zone));
    let month = start_of_day(now.date().first_of_month(), time_zone);
    let year = start_of_day(now.date().first_of_year(), time_zone);

    let shifted = |moment: &Option<ZonedDateTime>, span: laravel::time::Span| {
        moment
            .as_ref()
            .and_then(|moment| moment.checked_add(span).ok())
    };

    match built_in {
        BuiltIn::Today => (today.clone(), shifted(&today, 1.day())),
        BuiltIn::Upcoming => (Some(now.clone()), None),
        BuiltIn::Past => (None, Some(now.clone())),
        BuiltIn::ThisWeek => (week.clone(), shifted(&week, 1.week())),
        BuiltIn::LastWeek => (shifted(&week, (-1).week()), week),
        BuiltIn::NextWeek => (shifted(&week, 1.week()), shifted(&week, 2.weeks())),
        BuiltIn::ThisMonth => (month.clone(), shifted(&month, 1.month())),
        BuiltIn::LastMonth => (shifted(&month, (-1).month()), month),
        BuiltIn::NextMonth => (shifted(&month, 1.month()), shifted(&month, 2.months())),
        BuiltIn::ThisYear => (year.clone(), shifted(&year, 1.year())),
    }
}

pub(crate) fn start_of_day(date: Date, time_zone: &TimeZone) -> Option<ZonedDateTime> {
    date.to_zoned_datetime(time_zone.clone()).ok()
}

pub(crate) fn day_after(date: Date, time_zone: &TimeZone) -> Option<ZonedDateTime> {
    start_of_day(date, time_zone)?.checked_add(1.day()).ok()
}

pub(crate) fn is_start_of_day(moment: &ZonedDateTime) -> bool {
    moment.hour() == 0 && moment.minute() == 0 && moment.second() == 0
}

pub(crate) fn stored_moment(moment: &ZonedDateTime) -> DateTime {
    let utc = moment.with_time_zone(TimeZone::UTC).datetime();
    let whole_seconds = Time::new(utc.hour(), utc.minute(), utc.second(), 0).unwrap_or(utc.time());

    utc.date().to_datetime(whole_seconds)
}

pub(crate) fn valid_date(value: &str) -> Option<Date> {
    let bytes = value.as_bytes();

    let is_shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());

    if !is_shaped {
        return None;
    }

    let number = |range: std::ops::Range<usize>| value[range].parse::<i16>().ok();

    Date::new(
        number(0..4)?,
        i8::try_from(number(5..7)?).ok()?,
        i8::try_from(number(8..10)?).ok()?,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use laravel::time::Weekday;
    use laravel::time::civil::date;
    use laravel::time::tz::TimeZone;

    use super::{DateRangePreset, is_start_of_day, stored_moment, valid_date};

    fn moment(text: &str, time_zone: &str) -> laravel::time::ZonedDateTime {
        text.parse::<laravel::time::civil::DateTime>()
            .unwrap()
            .to_zoned_datetime(TimeZone::get(time_zone).unwrap())
            .unwrap()
    }

    fn bounds(preset: &DateRangePreset, now: &laravel::time::ZonedDateTime) -> (String, String) {
        bounds_from(preset, now, Weekday::Monday)
    }

    fn bounds_from(
        preset: &DateRangePreset,
        now: &laravel::time::ZonedDateTime,
        week_start: Weekday,
    ) -> (String, String) {
        let (from, until) = preset.range(now, week_start);
        let text = |value: Option<laravel::time::ZonedDateTime>| {
            value.map_or_else(|| "-".to_owned(), |value| stored_moment(&value).to_string())
        };

        (text(from), text(until))
    }

    #[test]
    fn it_accepts_only_real_dates_written_as_year_month_day() {
        assert_eq!(valid_date("2026-10-05"), Some(date(2026, 10, 5)));
        assert_eq!(valid_date("2024-02-29"), Some(date(2024, 2, 29)));
        assert_eq!(valid_date("0999-01-01"), Some(date(999, 1, 1)));

        for invalid in [
            "2026-02-30",
            "2026-13-01",
            "2026-1-05",
            "2026-10-5",
            "26-10-05",
            "2026/10/05",
            "2026-10-05 ",
            "+026-10-05",
            "2026-1a-05",
            "nonsense",
            "",
        ] {
            assert_eq!(valid_date(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn it_starts_the_week_on_monday_and_follows_daylight_saving_time() {
        let now = moment("2026-10-19T01:30:00", "Europe/Amsterdam");

        assert_eq!(
            bounds(&DateRangePreset::this_week(), &now),
            (
                "2026-10-18T22:00:00".to_owned(),
                "2026-10-25T23:00:00".to_owned()
            )
        );
        assert_eq!(
            bounds(&DateRangePreset::last_week(), &now),
            (
                "2026-10-11T22:00:00".to_owned(),
                "2026-10-18T22:00:00".to_owned()
            )
        );
    }

    #[test]
    fn it_starts_the_week_on_the_chosen_weekday() {
        let now = moment("2026-10-14T12:00:00", "UTC");

        assert_eq!(
            bounds_from(&DateRangePreset::this_week(), &now, Weekday::Sunday),
            (
                "2026-10-11T00:00:00".to_owned(),
                "2026-10-18T00:00:00".to_owned()
            )
        );
    }

    #[test]
    fn it_computes_month_and_year_ranges_from_the_first_day() {
        let now = moment("2026-01-31T12:00:00", "UTC");

        assert_eq!(
            bounds(&DateRangePreset::last_month(), &now),
            (
                "2025-12-01T00:00:00".to_owned(),
                "2026-01-01T00:00:00".to_owned()
            )
        );
        assert_eq!(
            bounds(&DateRangePreset::next_month(), &now),
            (
                "2026-02-01T00:00:00".to_owned(),
                "2026-03-01T00:00:00".to_owned()
            )
        );
        assert_eq!(
            bounds(&DateRangePreset::this_year(), &now),
            (
                "2026-01-01T00:00:00".to_owned(),
                "2027-01-01T00:00:00".to_owned()
            )
        );
    }

    #[test]
    fn it_drops_fractions_of_a_second_from_a_stored_moment() {
        let now = moment("2026-10-18T23:30:15.987654", "UTC");

        assert_eq!(stored_moment(&now).to_string(), "2026-10-18T23:30:15");
        assert!(!is_start_of_day(&now));
        assert!(is_start_of_day(&moment("2026-10-18T00:00:00.5", "UTC")));
    }
}
