// Local-time formatting for clipboard timestamps.

use jiff::{Timestamp, Zoned, tz::TimeZone};

pub fn format_local_datetime(timestamp: f64) -> String {
    use crate::core::clipboard::{DateTimeParts, format_datetime_parts, utc_datetime_parts};

    fn parts(zoned: &Zoned) -> DateTimeParts {
        DateTimeParts {
            year: zoned.year() as i32,
            month: zoned.month() as u32,
            day: zoned.day() as u32,
            hour: zoned.hour() as u32,
            minute: zoned.minute() as u32,
            second: zoned.second() as u32,
        }
    }

    fn local_time(seconds: f64) -> Option<Zoned> {
        let seconds = seconds.max(0.0).floor() as i64;
        let milliseconds = (seconds as i128) * 1000;
        let timestamp = Timestamp::from_millisecond(i64::try_from(milliseconds).ok()?).ok()?;
        Some(timestamp.to_zoned(TimeZone::system()))
    }

    let now = Zoned::now();
    let local = local_time(timestamp);
    let local_parts = local.as_ref().map(parts);
    let now_parts = parts(&now);
    if let Some(local_parts) = local_parts {
        format_datetime_parts(local_parts, now_parts)
    } else {
        format_datetime_parts(
            utc_datetime_parts(timestamp),
            utc_datetime_parts(crate::app::now_secs()),
        )
    }
}
