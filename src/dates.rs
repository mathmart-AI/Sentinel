//! Dates crossing the Windows boundary. Unspecified WMI offsets and invalid
//! timestamps are never accepted as evidence of a recent restore point.
use time::{Date, OffsetDateTime, PrimitiveDateTime, UtcOffset, macros::format_description};

pub fn local_now() -> OffsetDateTime {
    OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc())
}

pub fn wmi(raw: &str) -> Option<OffsetDateTime> {
    if !raw.is_ascii() || raw.len() != 25 || !matches!(raw.as_bytes()[21], b'+' | b'-') {
        return None;
    }
    let minutes = raw[21..].parse::<i32>().ok()?;
    let offset = UtcOffset::from_whole_seconds(minutes * 60).ok()?;
    let date = PrimitiveDateTime::parse(
        &raw[..21],
        format_description!("[year][month][day][hour][minute][second].[subsecond digits:6]"),
    )
    .ok()?;
    Some(date.assume_offset(offset))
}

pub fn day(date: Date) -> String {
    date.format(format_description!("[day]/[month]/[year]"))
        .unwrap_or_default()
}

pub fn clock(t: OffsetDateTime) -> String {
    t.format(format_description!("[hour]:[minute]"))
        .unwrap_or_default()
}

pub fn timestamp(t: OffsetDateTime) -> String {
    format!("{} · {}", day(t.date()), clock(t))
}

pub fn stamp(t: OffsetDateTime) -> String {
    t.to_offset(UtcOffset::UTC)
        .format(format_description!(
            "[year][month][day][hour][minute][second][subsecond digits:9]"
        ))
        .unwrap_or_default()
}

#[test]
fn wmi_timestamps_have_an_explicit_offset_and_fraction() {
    let a = wmi("20261122123456.123456+060").unwrap();
    let b = wmi("20261122113456.123456+000").unwrap();
    assert_eq!(a, b);
    assert_eq!(timestamp(a), "22/11/2026 · 12:34");
    assert_eq!(stamp(a), "20261122113456123456000");
    for invalid in [
        "",
        "20261122123456.123456+***",
        "20260230113456.123456+000",
        "20261122123456.1234560000",
    ] {
        assert!(wmi(invalid).is_none());
    }
}
