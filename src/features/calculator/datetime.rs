use jiff::civil::{Date, DateTime, ISOWeekDate, Weekday};
use jiff::tz::{Offset, TimeZone};
use jiff::{Span, Timestamp, Zoned};

use super::format::{format_date, format_time, format_timespan, NumberFormat};
use super::result::CalcKind;
use super::units::{lookup_unit, TIME};

pub struct DateTimeContext {
    pub now: Timestamp,
    pub local_tz: TimeZone,
    pub today: Date,
    pub now_local: Zoned,
}

impl DateTimeContext {
    pub fn new(now_secs: f64, local_tz: TimeZone) -> Option<Self> {
        let now = Timestamp::from_second(now_secs as i64).ok()?;
        let now_local = now.to_zoned(local_tz.clone());
        let today = now_local.date();
        Some(Self {
            now,
            local_tz,
            today,
            now_local,
        })
    }
}

pub struct DateTimeAnswer {
    pub answer: String,
    pub raw: String,
    pub kind: CalcKind,
    pub can_chain: bool,
}

const ZONE_ALIASES: &[(&str, &str)] = &[
    ("utc", "UTC"),
    ("gmt", "UTC"),
    ("z", "UTC"),
    ("zulu", "UTC"),
    ("ldn", "Europe/London"),
    ("london", "Europe/London"),
    ("uk", "Europe/London"),
    ("britain", "Europe/London"),
    ("sf", "America/Los_Angeles"),
    ("sfo", "America/Los_Angeles"),
    ("san francisco", "America/Los_Angeles"),
    ("san fran", "America/Los_Angeles"),
    ("bay area", "America/Los_Angeles"),
    ("la", "America/Los_Angeles"),
    ("lax", "America/Los_Angeles"),
    ("los angeles", "America/Los_Angeles"),
    ("seattle", "America/Los_Angeles"),
    ("pst", "America/Los_Angeles"),
    ("pdt", "America/Los_Angeles"),
    ("nyc", "America/New_York"),
    ("ny", "America/New_York"),
    ("new york", "America/New_York"),
    ("jfk", "America/New_York"),
    ("newark", "America/New_York"),
    ("boston", "America/New_York"),
    ("miami", "America/New_York"),
    ("atlanta", "America/New_York"),
    ("washington", "America/New_York"),
    ("dc", "America/New_York"),
    ("est", "America/New_York"),
    ("edt", "America/New_York"),
    ("eastern", "America/New_York"),
    ("chi", "America/Chicago"),
    ("ord", "America/Chicago"),
    ("chicago", "America/Chicago"),
    ("dallas", "America/Chicago"),
    ("houston", "America/Chicago"),
    ("cst", "America/Chicago"),
    ("cdt", "America/Chicago"),
    ("central", "America/Chicago"),
    ("denver", "America/Denver"),
    ("mst", "America/Denver"),
    ("mdt", "America/Denver"),
    ("mountain", "America/Denver"),
    ("phoenix", "America/Phoenix"),
    ("anchorage", "America/Anchorage"),
    ("alaska", "America/Anchorage"),
    ("honolulu", "Pacific/Honolulu"),
    ("hawaii", "Pacific/Honolulu"),
    ("toronto", "America/Toronto"),
    ("yyz", "America/Toronto"),
    ("vancouver", "America/Vancouver"),
    ("mexico city", "America/Mexico_City"),
    ("cdmx", "America/Mexico_City"),
    ("havana", "America/Havana"),
    ("cuba", "America/Havana"),
    ("sao paulo", "America/Sao_Paulo"),
    ("são paulo", "America/Sao_Paulo"),
    ("gru", "America/Sao_Paulo"),
    ("buenos aires", "America/Argentina/Buenos_Aires"),
    ("eze", "America/Argentina/Buenos_Aires"),
    ("bogota", "America/Bogota"),
    ("bog", "America/Bogota"),
    ("lima", "America/Lima"),
    ("santiago", "America/Santiago"),
    ("paris", "Europe/Paris"),
    ("cdg", "Europe/Paris"),
    ("france", "Europe/Paris"),
    ("berlin", "Europe/Berlin"),
    ("fra", "Europe/Berlin"),
    ("germany", "Europe/Berlin"),
    ("frankfurt", "Europe/Berlin"),
    ("munich", "Europe/Berlin"),
    ("madrid", "Europe/Madrid"),
    ("bcn", "Europe/Madrid"),
    ("barcelona", "Europe/Madrid"),
    ("spain", "Europe/Madrid"),
    ("rome", "Europe/Rome"),
    ("milan", "Europe/Rome"),
    ("italy", "Europe/Rome"),
    ("amsterdam", "Europe/Amsterdam"),
    ("ams", "Europe/Amsterdam"),
    ("netherlands", "Europe/Amsterdam"),
    ("brussels", "Europe/Brussels"),
    ("zurich", "Europe/Zurich"),
    ("vienna", "Europe/Vienna"),
    ("stockholm", "Europe/Stockholm"),
    ("oslo", "Europe/Oslo"),
    ("copenhagen", "Europe/Copenhagen"),
    ("helsinki", "Europe/Helsinki"),
    ("warsaw", "Europe/Warsaw"),
    ("prague", "Europe/Prague"),
    ("budapest", "Europe/Budapest"),
    ("athens", "Europe/Athens"),
    ("istanbul", "Europe/Istanbul"),
    ("moscow", "Europe/Moscow"),
    ("russia", "Europe/Moscow"),
    ("kyiv", "Europe/Kyiv"),
    ("kiev", "Europe/Kyiv"),
    ("dubai", "Asia/Dubai"),
    ("dxb", "Asia/Dubai"),
    ("uae", "Asia/Dubai"),
    ("riyadh", "Asia/Riyadh"),
    ("tel aviv", "Asia/Jerusalem"),
    ("jerusalem", "Asia/Jerusalem"),
    ("mumbai", "Asia/Kolkata"),
    ("delhi", "Asia/Kolkata"),
    ("new delhi", "Asia/Kolkata"),
    ("india", "Asia/Kolkata"),
    ("ist", "Asia/Kolkata"),
    ("bangalore", "Asia/Kolkata"),
    ("bengaluru", "Asia/Kolkata"),
    ("karachi", "Asia/Karachi"),
    ("dhaka", "Asia/Dhaka"),
    ("bangkok", "Asia/Bangkok"),
    ("singapore", "Asia/Singapore"),
    ("sg", "Asia/Singapore"),
    ("kuala lumpur", "Asia/Kuala_Lumpur"),
    ("jakarta", "Asia/Jakarta"),
    ("manila", "Asia/Manila"),
    ("hong kong", "Asia/Hong_Kong"),
    ("hk", "Asia/Hong_Kong"),
    ("shanghai", "Asia/Shanghai"),
    ("beijing", "Asia/Shanghai"),
    ("china", "Asia/Shanghai"),
    ("taipei", "Asia/Taipei"),
    ("seoul", "Asia/Seoul"),
    ("korea", "Asia/Seoul"),
    ("tokyo", "Asia/Tokyo"),
    ("hnd", "Asia/Tokyo"),
    ("nrt", "Asia/Tokyo"),
    ("japan", "Asia/Tokyo"),
    ("jst", "Asia/Tokyo"),
    ("sydney", "Australia/Sydney"),
    ("syd", "Australia/Sydney"),
    ("melbourne", "Australia/Melbourne"),
    ("brisbane", "Australia/Brisbane"),
    ("perth", "Australia/Perth"),
    ("auckland", "Pacific/Auckland"),
    ("nz", "Pacific/Auckland"),
    ("johannesburg", "Africa/Johannesburg"),
    ("jnb", "Africa/Johannesburg"),
    ("cape town", "Africa/Johannesburg"),
    ("cairo", "Africa/Cairo"),
    ("lagos", "Africa/Lagos"),
    ("nairobi", "Africa/Nairobi"),
    ("casablanca", "Africa/Casablanca"),
    ("tunis", "Africa/Tunis"),
    ("algiers", "Africa/Algiers"),
    ("accra", "Africa/Accra"),
    ("dakar", "Africa/Dakar"),
    ("addis ababa", "Africa/Addis_Ababa"),
];

pub fn resolve_zone(name: &str) -> Option<TimeZone> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(zone) = parse_offset_zone(trimmed) {
        return Some(zone);
    }
    let lower = trimmed.to_lowercase();
    if matches!(lower.as_str(), "utc" | "gmt" | "z" | "zulu") {
        return Some(TimeZone::UTC);
    }
    if let Ok(zone) = TimeZone::get(trimmed) {
        return Some(zone);
    }
    let iana = ZONE_ALIASES
        .iter()
        .find(|(alias, _)| *alias == lower)
        .map(|(_, iana)| *iana)?;
    TimeZone::get(iana).ok()
}

fn parse_offset_zone(input: &str) -> Option<TimeZone> {
    let lower = input.trim().to_lowercase();
    let rest = lower
        .strip_prefix("utc")
        .or_else(|| lower.strip_prefix("gmt"))
        .unwrap_or(lower.as_str());
    let (sign, rest) = if let Some(rest) = rest.strip_prefix('+') {
        (1i32, rest)
    } else if let Some(rest) = rest.strip_prefix('-') {
        (-1i32, rest)
    } else {
        return None;
    };
    if rest.is_empty() {
        return None;
    }
    let (hours, minutes) = if let Some((hours, minutes)) = rest.split_once(':') {
        (hours.parse::<i32>().ok()?, minutes.parse::<i32>().ok()?)
    } else {
        (rest.parse::<i32>().ok()?, 0)
    };
    if hours > 14 || minutes >= 60 {
        return None;
    }
    let seconds = sign * (hours * 3600 + minutes * 60);
    let offset = Offset::from_seconds(seconds).ok()?;
    Some(TimeZone::fixed(offset))
}

pub fn evaluate_datetime(
    query: &str,
    ctx: &DateTimeContext,
    _format: NumberFormat,
) -> Option<DateTimeAnswer> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    match lower.as_str() {
        "now" => {
            let answer = format!(
                "{}, {}",
                format_date(ctx.now_local.date(), true),
                format_time(ctx.now_local.hour(), ctx.now_local.minute())
            );
            return Some(date_answer(answer, CalcKind::Time));
        }
        "today" => {
            return Some(date_answer(
                format_date(ctx.today, true),
                CalcKind::Date,
            ))
        }
        "tomorrow" => {
            let date = ctx.today.tomorrow().ok()?;
            return Some(date_answer(format_date(date, true), CalcKind::Date));
        }
        "yesterday" => {
            let date = ctx.today.yesterday().ok()?;
            return Some(date_answer(format_date(date, true), CalcKind::Date));
        }
        "time" => {
            return Some(date_answer(
                format_time(ctx.now_local.hour(), ctx.now_local.minute()),
                CalcKind::Time,
            ))
        }
        _ => {}
    }

    if let Some(answer) = evaluate_time_queries(&lower, ctx) {
        return Some(answer);
    }
    if let Some(answer) = evaluate_day_queries(&lower, ctx) {
        return Some(answer);
    }
    if let Some(answer) = evaluate_relative_date(&lower, ctx) {
        return Some(answer);
    }
    if let Some(answer) = evaluate_week_query(&lower, ctx) {
        return Some(answer);
    }
    if let Some(answer) = evaluate_unix_queries(&lower, ctx) {
        return Some(answer);
    }
    if let Some(answer) = evaluate_date_arithmetic(&lower, ctx) {
        return Some(answer);
    }
    if let Some(answer) = evaluate_time_arithmetic(&lower, ctx) {
        return Some(answer);
    }
    if let Some(answer) = evaluate_time_zone_conversion(trimmed, ctx) {
        return Some(answer);
    }
    if let Some(answer) = evaluate_weekday(&lower, ctx) {
        return Some(answer);
    }
    None
}

fn date_answer(answer: String, kind: CalcKind) -> DateTimeAnswer {
    DateTimeAnswer {
        raw: answer.clone(),
        answer,
        kind,
        can_chain: false,
    }
}

fn evaluate_time_queries(lower: &str, ctx: &DateTimeContext) -> Option<DateTimeAnswer> {
    if let Some(rest) = lower.strip_prefix("time diff ").or_else(|| lower.strip_prefix("diff ")) {
        let zone = resolve_zone(rest.trim())?;
        let local_offset = ctx.local_tz.to_offset(ctx.now).seconds();
        let target_offset = zone.to_offset(ctx.now).seconds();
        let difference = target_offset - local_offset;
        let answer = if difference == 0 {
            "same time".to_string()
        } else {
            let sign = if difference > 0 { "+" } else { "-" };
            format!("{sign}{}", format_timespan(difference.abs() as f64))
        };
        return Some(date_answer(answer, CalcKind::TimeZone));
    }

    let rest = lower.strip_prefix("time in ")?;
    if let Some(answer) = evaluate_time_in_zone_plus_duration(rest, ctx) {
        return Some(answer);
    }
    if let Some(answer) = evaluate_time_in_duration_in_zone(rest, ctx) {
        return Some(answer);
    }
    if let Some(seconds) = parse_duration(rest) {
        let target = ctx
            .now
            .checked_add(Span::new().seconds(seconds.round() as i64))
            .ok()?
            .to_zoned(ctx.local_tz.clone());
        return Some(date_answer(
            format_time(target.hour(), target.minute()),
            CalcKind::Time,
        ));
    }
    let zone = resolve_zone(rest)?;
    let target = ctx.now.to_zoned(zone);
    Some(date_answer(
        format_time(target.hour(), target.minute()),
        CalcKind::TimeZone,
    ))
}

fn evaluate_time_in_zone_plus_duration(rest: &str, ctx: &DateTimeContext) -> Option<DateTimeAnswer> {
    let (left, sign, right) = split_signed_suffix(rest)?;
    let zone = resolve_zone(left)?;
    let seconds = parse_duration(right)? * sign;
    let zoned = ctx.now.to_zoned(zone);
    let target = zoned
        .checked_add(Span::new().seconds(seconds.round() as i64))
        .ok()?;
    Some(date_answer(
        format_time(target.hour(), target.minute()),
        CalcKind::TimeZone,
    ))
}

fn evaluate_time_in_duration_in_zone(
    rest: &str,
    ctx: &DateTimeContext,
) -> Option<DateTimeAnswer> {
    let (duration_part, zone_part) = rest.rsplit_once(" in ")?;
    let seconds = parse_duration(duration_part)?;
    let zone = resolve_zone(zone_part)?;
    let target = ctx
        .now
        .checked_add(Span::new().seconds(seconds.round() as i64))
        .ok()?
        .to_zoned(zone);
    Some(date_answer(
        format_time(target.hour(), target.minute()),
        CalcKind::TimeZone,
    ))
}

fn split_signed_suffix(input: &str) -> Option<(&str, f64, &str)> {
    if let Some((left, right)) = input.rsplit_once(" + ") {
        return Some((left.trim(), 1.0, right.trim()));
    }
    if let Some((left, right)) = input.rsplit_once(" - ") {
        return Some((left.trim(), -1.0, right.trim()));
    }
    None
}

fn evaluate_day_queries(lower: &str, ctx: &DateTimeContext) -> Option<DateTimeAnswer> {
    if lower == "days left in this month" {
        let last = ctx.today.last_of_month();
        let days = (last.duration_since(ctx.today).as_secs_f64() / 86_400.0).round() as i64;
        return Some(date_answer(format_days(days), CalcKind::Date));
    }
    if lower == "workdays left in this month" {
        let last = ctx.today.last_of_month();
        let mut cursor = ctx.today.tomorrow().ok()?;
        let mut count = 0i64;
        while cursor <= last {
            if !matches!(cursor.weekday(), Weekday::Saturday | Weekday::Sunday) {
                count += 1;
            }
            cursor = cursor.tomorrow().ok()?;
        }
        return Some(date_answer(format_days(count), CalcKind::Date));
    }
    if let Some(rest) = lower.strip_prefix("days until ") {
        let target = parse_date_with_direction(rest, ctx.today, true)?;
        let days = (target.duration_since(ctx.today).as_secs_f64() / 86_400.0).round() as i64;
        return Some(date_answer(format_days(days), CalcKind::Date));
    }
    if let Some(rest) = lower.strip_prefix("days since ") {
        let target = parse_date_with_direction(rest, ctx.today, false)?;
        let days = (ctx.today.duration_since(target).as_secs_f64() / 86_400.0).round() as i64;
        return Some(date_answer(format_days(days), CalcKind::Date));
    }
    None
}

fn format_days(days: i64) -> String {
    if days == 1 {
        "1 day".to_string()
    } else if days == -1 {
        "-1 day".to_string()
    } else {
        format!("{days} days")
    }
}

fn evaluate_relative_date(lower: &str, ctx: &DateTimeContext) -> Option<DateTimeAnswer> {
    if let Some((weekday, rest)) = split_weekday_prefix(lower) {
        if let Some(rest) = rest.strip_prefix("in ") {
            let (amount, unit) = parse_amount_unit(rest)?;
            let base = add_date_span(ctx.today, amount, unit)?;
            let days = base.weekday().until(weekday) as i64;
            let target = base.checked_add(Span::new().days(days)).ok()?;
            return Some(date_answer(
                format_date(target, target.year() != ctx.today.year()),
                CalcKind::Date,
            ));
        }
        if rest.is_empty() {
            let days = ctx.today.weekday().until(weekday) as i64;
            let target = ctx.today.checked_add(Span::new().days(days)).ok()?;
            return Some(date_answer(
                format_date(target, target.year() != ctx.today.year()),
                CalcKind::Date,
            ));
        }
    }
    if let Some(rest) = lower.strip_prefix("next ") {
        let weekday = parse_weekday(rest)?;
        let mut days = ctx.today.weekday().until(weekday) as i64;
        if days == 0 {
            days = 7;
        }
        let target = ctx.today.checked_add(Span::new().days(days)).ok()?;
        return Some(date_answer(
            format_date(target, target.year() != ctx.today.year()),
            CalcKind::Date,
        ));
    }
    if let Some(rest) = lower.strip_prefix("last ") {
        let weekday = parse_weekday(rest)?;
        let mut days = weekday.until(ctx.today.weekday()) as i64;
        if days == 0 {
            days = 7;
        }
        let target = ctx.today.checked_sub(Span::new().days(days)).ok()?;
        return Some(date_answer(
            format_date(target, target.year() != ctx.today.year()),
            CalcKind::Date,
        ));
    }
    if let Some(rest) = lower.strip_prefix("in ") {
        let (amount, unit) = parse_amount_unit(rest)?;
        let target = add_date_span(ctx.today, amount, unit)?;
        return Some(date_answer(
            format_date(target, target.year() != ctx.today.year()),
            CalcKind::Date,
        ));
    }
    if let Some(rest) = lower.strip_suffix(" from now").or_else(|| lower.strip_suffix(" from today")) {
        let (amount, unit) = parse_amount_unit(rest)?;
        let target = add_date_span(ctx.today, amount, unit)?;
        return Some(date_answer(
            format_date(target, target.year() != ctx.today.year()),
            CalcKind::Date,
        ));
    }
    if let Some(rest) = lower.strip_suffix(" ago") {
        let (amount, unit) = parse_amount_unit(rest)?;
        let target = add_date_span(ctx.today, -amount, unit)?;
        return Some(date_answer(
            format_date(target, target.year() != ctx.today.year()),
            CalcKind::Date,
        ));
    }
    None
}

fn split_weekday_prefix(input: &str) -> Option<(Weekday, &str)> {
    let mut parts = input.splitn(2, ' ');
    let first = parts.next()?;
    let weekday = parse_weekday(first)?;
    let rest = parts.next().unwrap_or("").trim();
    Some((weekday, rest))
}

fn parse_weekday(input: &str) -> Option<Weekday> {
    match input.trim().to_lowercase().as_str() {
        "monday" | "mon" => Some(Weekday::Monday),
        "tuesday" | "tue" | "tues" => Some(Weekday::Tuesday),
        "wednesday" | "wed" | "weds" => Some(Weekday::Wednesday),
        "thursday" | "thu" | "thur" | "thurs" => Some(Weekday::Thursday),
        "friday" | "fri" => Some(Weekday::Friday),
        "saturday" | "sat" => Some(Weekday::Saturday),
        "sunday" | "sun" => Some(Weekday::Sunday),
        _ => None,
    }
}

fn parse_amount_unit(input: &str) -> Option<(i64, &str)> {
    let trimmed = input.trim();
    let split = trimmed.find(|ch: char| !ch.is_ascii_digit() && ch != '-' && ch != '+')?;
    let amount = trimmed[..split].trim().parse::<i64>().ok()?;
    let unit = trimmed[split..].trim();
    if unit.is_empty() {
        return None;
    }
    Some((amount, unit))
}

fn add_date_span(date: Date, amount: i64, unit: &str) -> Option<Date> {
    let unit = unit.trim().to_lowercase();
    let span = match unit.as_str() {
        "day" | "days" | "d" => Span::new().days(amount),
        "week" | "weeks" | "wk" | "wks" => Span::new().weeks(amount),
        "month" | "months" | "mo" => Span::new().months(amount),
        "year" | "years" | "yr" | "yrs" => Span::new().years(amount),
        _ => return None,
    };
    date.checked_add(span).ok()
}

fn evaluate_week_query(lower: &str, ctx: &DateTimeContext) -> Option<DateTimeAnswer> {
    let rest = lower.strip_prefix("week ")?;
    let mut parts = rest.split_whitespace();
    let week = parts.next()?.parse::<i8>().ok()?;
    let year = parts
        .next()
        .and_then(|year| year.parse::<i16>().ok())
        .unwrap_or(ctx.today.year());
    let monday = ISOWeekDate::new(year, week, Weekday::Monday).ok()?.date();
    let sunday = ISOWeekDate::new(year, week, Weekday::Sunday).ok()?.date();
    let answer = format!(
        "{} – {}",
        format_date(monday, monday.year() != ctx.today.year()),
        format_date(sunday, true)
    );
    Some(date_answer(answer, CalcKind::Date))
}

fn evaluate_unix_queries(lower: &str, ctx: &DateTimeContext) -> Option<DateTimeAnswer> {
    if let Some(rest) = lower.strip_prefix("unix ") {
        let timestamp = rest.trim().parse::<i64>().ok()?;
        let zoned = Timestamp::from_second(timestamp).ok()?.to_zoned(ctx.local_tz.clone());
        let answer = format!(
            "{}, {}",
            format_date(zoned.date(), true),
            format_time(zoned.hour(), zoned.minute())
        );
        return Some(date_answer(answer, CalcKind::Date));
    }
    if let Some(rest) = lower.strip_suffix(" to date") {
        let timestamp = rest.trim().parse::<i64>().ok()?;
        let zoned = Timestamp::from_second(timestamp).ok()?.to_zoned(ctx.local_tz.clone());
        let answer = format!(
            "{}, {}",
            format_date(zoned.date(), true),
            format_time(zoned.hour(), zoned.minute())
        );
        return Some(date_answer(answer, CalcKind::Date));
    }
    if lower == "now to unix" {
        return Some(date_answer(ctx.now.as_second().to_string(), CalcKind::Time));
    }
    if let Some(rest) = lower.strip_prefix("from ") {
        let (start, end) = rest.split_once(" to ")?;
        let start = start.trim().parse::<i64>().ok()?;
        let end = end.trim().parse::<i64>().ok()?;
        let answer = format_timespan((end - start) as f64);
        return Some(date_answer(answer, CalcKind::Timespan));
    }
    None
}

fn evaluate_date_arithmetic(lower: &str, ctx: &DateTimeContext) -> Option<DateTimeAnswer> {
    let (left, sign, right) = split_signed_suffix(lower)?;
    let amount = right.trim().parse::<i64>().ok()? * sign as i64;
    let date = parse_date_with_direction(left, ctx.today, true)?;
    let target = date.checked_add(Span::new().days(amount)).ok()?;
    Some(date_answer(
        format_date(target, target.year() != ctx.today.year()),
        CalcKind::Date,
    ))
}

fn evaluate_time_arithmetic(lower: &str, ctx: &DateTimeContext) -> Option<DateTimeAnswer> {
    let (left, sign, right) = split_signed_suffix(lower)?;
    let (hour, minute, second) = parse_time(left)?;
    let amount = right.trim().parse::<i64>().ok()? * sign as i64;
    let today = ctx.today;
    let datetime = DateTime::new(
        today.year(),
        today.month(),
        today.day(),
        hour,
        minute,
        second,
        0,
    )
    .ok()?;
    let zoned = datetime.to_zoned(ctx.local_tz.clone()).ok()?;
    let target = zoned.checked_add(Span::new().hours(amount)).ok()?;
    let mut answer = format_time(target.hour(), target.minute());
    if target.date() != today {
        let difference = (target.date().duration_since(today).as_secs_f64() / 86_400.0).round() as i64;
        if difference > 0 {
            answer.push_str(&format!(" (+{difference}d)"));
        } else if difference < 0 {
            answer.push_str(&format!(" ({difference}d)"));
        }
    }
    Some(date_answer(answer, CalcKind::Time))
}

fn evaluate_weekday(lower: &str, ctx: &DateTimeContext) -> Option<DateTimeAnswer> {
    let weekday = parse_weekday(lower)?;
    let days = ctx.today.weekday().until(weekday) as i64;
    let target = ctx.today.checked_add(Span::new().days(days)).ok()?;
    Some(date_answer(
        format_date(target, target.year() != ctx.today.year()),
        CalcKind::Date,
    ))
}

pub fn parse_date_with_direction(input: &str, today: Date, prefer_future: bool) -> Option<Date> {
    let lower = input.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }
    match lower.as_str() {
        "today" => return Some(today),
        "tomorrow" => return today.tomorrow().ok(),
        "yesterday" => return today.yesterday().ok(),
        "christmas" | "xmas" => return occurrence(today, 12, 25, prefer_future),
        "new year" | "new years" | "new year's" | "new years day" => {
            return occurrence(today, 1, 1, prefer_future)
        }
        "halloween" => return occurrence(today, 10, 31, prefer_future),
        "valentine's" | "valentines" | "valentine's day" => {
            return occurrence(today, 2, 14, prefer_future)
        }
        _ => {}
    }
    if let Some(date) = parse_iso_date(&lower) {
        return Some(date);
    }
    parse_named_date(&lower, today, prefer_future)
}

fn occurrence(today: Date, month: i8, day: i8, prefer_future: bool) -> Option<Date> {
    let this_year = Date::new(today.year(), month, day).ok()?;
    if prefer_future {
        if this_year >= today {
            Some(this_year)
        } else {
            Date::new(today.year() + 1, month, day).ok()
        }
    } else if this_year <= today {
        Some(this_year)
    } else {
        Date::new(today.year() - 1, month, day).ok()
    }
}

fn parse_iso_date(input: &str) -> Option<Date> {
    let mut parts = input.split('-');
    let year = parts.next()?.parse::<i16>().ok()?;
    let month = parts.next()?.parse::<i8>().ok()?;
    let day = parts.next()?.parse::<i8>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Date::new(year, month, day).ok()
}

fn parse_named_date(input: &str, today: Date, prefer_future: bool) -> Option<Date> {
    let cleaned = input.replace(',', " ");
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let mut month = None;
    let mut month_index = 0usize;
    for (index, token) in tokens.iter().enumerate() {
        if let Some(value) = parse_month(token) {
            month = Some(value);
            month_index = index;
            break;
        }
    }
    let month = month?;
    let mut day = None;
    let mut year = None;
    for (index, token) in tokens.iter().enumerate() {
        if index == month_index {
            continue;
        }
        let token = token.trim_end_matches(|ch: char| ch.is_ascii_alphabetic());
        if token.len() == 4 && token.chars().all(|ch| ch.is_ascii_digit()) {
            year = token.parse::<i16>().ok();
        } else if let Ok(value) = token.parse::<i8>() {
            if day.is_none() {
                day = Some(value);
            }
        }
    }
    let day = day.unwrap_or(1);
    if let Some(year) = year {
        return Date::new(year, month, day).ok();
    }
    let this_year = Date::new(today.year(), month, day).ok()?;
    if prefer_future {
        if this_year >= today {
            Some(this_year)
        } else {
            Date::new(today.year() + 1, month, day).ok()
        }
    } else if this_year <= today {
        Some(this_year)
    } else {
        Date::new(today.year() - 1, month, day).ok()
    }
}

fn parse_month(token: &str) -> Option<i8> {
    match token.trim().to_lowercase().as_str() {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

pub fn parse_time(input: &str) -> Option<(i8, i8, i8)> {
    let lower = input.trim().to_lowercase();
    if lower == "noon" {
        return Some((12, 0, 0));
    }
    if lower == "midnight" {
        return Some((0, 0, 0));
    }
    let (body, meridiem) = if let Some(body) = lower.strip_suffix("am") {
        (body.trim(), Some(false))
    } else if let Some(body) = lower.strip_suffix("pm") {
        (body.trim(), Some(true))
    } else {
        (lower.as_str(), None)
    };
    if meridiem.is_none() && !body.contains(':') {
        return None;
    }
    let mut parts = body.split(':');
    let hour = parts.next()?.trim().parse::<i8>().ok()?;
    let minute = parts
        .next()
        .map(|value| value.trim().parse::<i8>().ok())
        .unwrap_or(Some(0))?;
    let second = parts
        .next()
        .map(|value| value.trim().parse::<i8>().ok())
        .unwrap_or(Some(0))?;
    if parts.next().is_some() {
        return None;
    }
    let mut hour = hour;
    if let Some(pm) = meridiem {
        if !(1..=12).contains(&hour) {
            return None;
        }
        if pm && hour < 12 {
            hour += 12;
        } else if !pm && hour == 12 {
            hour = 0;
        }
    }
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=59).contains(&second) {
        return None;
    }
    Some((hour, minute, second))
}

pub fn parse_duration(input: &str) -> Option<f64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut total = 0.0;
    let mut rest = trimmed;
    let mut parsed_any = false;
    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let number_end = rest
            .find(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == ','))
            .unwrap_or(rest.len());
        if number_end == 0 {
            return None;
        }
        let number_text = rest[..number_end].replace(',', ".");
        let value = number_text.parse::<f64>().ok()?;
        rest = rest[number_end..].trim_start();
        let unit_end = rest
            .find(|ch: char| !(ch.is_alphabetic() || ch == '/'))
            .unwrap_or(rest.len());
        if unit_end == 0 {
            return None;
        }
        let unit_text = &rest[..unit_end];
        rest = &rest[unit_end..];
        let unit = lookup_unit(unit_text)?;
        if unit.dims[TIME] != 1
            || unit
                .dims
                .iter()
                .enumerate()
                .any(|(index, exponent)| index != TIME && *exponent != 0)
        {
            return None;
        }
        total += value * unit.factor;
        parsed_any = true;
    }
    if parsed_any { Some(total) } else { None }
}

pub fn evaluate_time_zone_conversion(
    query: &str,
    ctx: &DateTimeContext,
) -> Option<DateTimeAnswer> {
    let lower = query.trim().to_lowercase();
    let (left, right) = lower.rsplit_once(" in ").or_else(|| lower.rsplit_once(" to "))?;
    let target_zone = resolve_zone(right.trim())?;
    let tokens: Vec<&str> = left.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let mut parsed = None;
    for split in 1..=tokens.len().min(3) {
        let time_part = tokens[..split].join(" ");
        let zone_part = tokens[split..].join(" ");
        if let Some(time) = parse_time(&time_part) {
            if zone_part.is_empty() {
                parsed = Some((time, ctx.local_tz.clone()));
                break;
            }
            if let Some(zone) = resolve_zone(&zone_part) {
                parsed = Some((time, zone));
                break;
            }
        }
    }
    let (time, source_zone) = parsed?;
    let source_today = ctx.now.to_zoned(source_zone.clone()).date();
    let datetime = DateTime::new(
        source_today.year(),
        source_today.month(),
        source_today.day(),
        time.0,
        time.1,
        time.2,
        0,
    )
    .ok()?;
    let source_zoned = datetime.to_zoned(source_zone).ok()?;
    let target = source_zoned.timestamp().to_zoned(target_zone);
    let mut answer = format_time(target.hour(), target.minute());
    let day_difference =
        (target.date().duration_since(source_today).as_secs_f64() / 86_400.0).round() as i64;
    if day_difference > 0 {
        answer.push_str(&format!(" (+{day_difference}d)"));
    } else if day_difference < 0 {
        answer.push_str(&format!(" ({day_difference}d)"));
    }
    Some(date_answer(answer, CalcKind::TimeZone))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> DateTimeContext {
        let now = jiff::civil::date(2026, 12, 26)
            .at(19, 50, 0, 0)
            .to_zoned(TimeZone::UTC)
            .unwrap()
            .timestamp()
            .as_second() as f64;
        DateTimeContext::new(now, TimeZone::UTC).unwrap()
    }

    fn answer(query: &str) -> Option<String> {
        let ctx = context();
        evaluate_datetime(query, &ctx, NumberFormat::DOT_COMMA)
            .or_else(|| evaluate_time_zone_conversion(query, &ctx))
            .map(|answer| answer.answer)
    }

    #[test]
    fn resolves_common_zones() {
        assert!(resolve_zone("sf").is_some());
        assert!(resolve_zone("ldn").is_some());
        assert!(resolve_zone("dubai").is_some());
        assert!(resolve_zone("UTC+5").is_some());
        assert!(resolve_zone("not a place").is_none());
    }

    #[test]
    fn formats_relative_dates() {
        assert_eq!(answer("today").as_deref(), Some("26 December 2026"));
        assert_eq!(answer("tomorrow").as_deref(), Some("27 December 2026"));
        assert_eq!(answer("yesterday").as_deref(), Some("25 December 2026"));
        assert_eq!(answer("35 days ago").as_deref(), Some("21 November"));
        assert_eq!(answer("in 3 weeks").as_deref(), Some("16 January 2027"));
        assert_eq!(answer("monday in 3 weeks").as_deref(), Some("18 January 2027"));
    }

    #[test]
    fn counts_days() {
        assert_eq!(answer("days until 25 Dec").as_deref(), Some("364 days"));
        assert_eq!(answer("days until 31 Mar").as_deref(), Some("95 days"));
        assert_eq!(answer("days left in this month").as_deref(), Some("5 days"));
    }

    #[test]
    fn formats_times_and_zones() {
        assert_eq!(answer("time").as_deref(), Some("19:50"));
        assert_eq!(answer("time in Dubai").as_deref(), Some("23:50"));
        assert_eq!(answer("time in 4 hours").as_deref(), Some("23:50"));
        assert_eq!(answer("time in 4 hours in Dubai").as_deref(), Some("03:50"));
        assert_eq!(answer("5pm ldn in sf").as_deref(), Some("09:00"));
        assert_eq!(answer("5pm ldn in tokyo").as_deref(), Some("02:00 (+1d)"));
        assert_eq!(answer("time diff paris").as_deref(), Some("+1 hour"));
    }

    #[test]
    fn parses_times_and_durations() {
        assert_eq!(parse_time("5pm"), Some((17, 0, 0)));
        assert_eq!(parse_time("5:30 pm"), Some((17, 30, 0)));
        assert_eq!(parse_time("12am"), Some((0, 0, 0)));
        assert_eq!(parse_time("17:00"), Some((17, 0, 0)));
        assert_eq!(parse_time("5"), None);
        assert_eq!(parse_duration("145 mins"), Some(8700.0));
        assert_eq!(parse_duration("1 hour 30 minutes"), Some(5400.0));
    }

    #[test]
    fn handles_date_arithmetic_and_weeks() {
        assert_eq!(answer("august 5 + 5").as_deref(), Some("10 August 2027"));
        assert_eq!(answer("3:45pm + 5").as_deref(), Some("20:45"));
        assert_eq!(answer("week 44 2026").as_deref(), Some("26 October – 1 November 2026"));
    }
}
