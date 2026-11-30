//! A local date and time in an IANA time zone, as UTC (PLAN §4a: star
//! maps). The time-zone database is bundled (jiff's copy of the IANA
//! tzdb), so historical rules, such as British Standard Time 1968–71, are
//! the same on every computer.

use jiff::civil::DateTime;
use jiff::tz::{AmbiguousOffset, TimeZone};

/// A moment, as UTC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    /// Seconds since 1970-01-01 00:00 UTC.
    pub unix: i64,
    /// The UTC time, ISO 8601 (for the steps and labels).
    pub utc: String,
    /// The offset used, e.g. "+01:00".
    pub offset: String,
    /// A note when the local time was skipped or repeated by a clock change.
    pub note: Option<String>,
}

/// `date` (YYYY-MM-DD) and `time` (HH:MM) in `zone` (e.g. "Europe/London").
///
/// # Errors
/// A date, time or zone that can't be read.
pub fn local(date: &str, time: &str, zone: &str) -> Result<Moment, String> {
    let dt: DateTime = format!("{date}T{time}")
        .parse()
        .map_err(|e| format!("couldn't read the date and time `{date} {time}`: {e}"))?;
    let tz = TimeZone::get(zone).map_err(|_| {
        format!("no time zone `{zone}`: use an IANA name such as Europe/London or America/New_York")
    })?;
    let amb = tz.to_ambiguous_timestamp(dt);
    let note = match amb.offset() {
        AmbiguousOffset::Unambiguous { .. } => None,
        AmbiguousOffset::Gap { before, after } => Some(format!(
            "{date} {time} didn't happen in {zone} (the clocks went from {before} to {after}); taken as {after}"
        )),
        AmbiguousOffset::Fold { before, after } => Some(format!(
            "{date} {time} happened twice in {zone} (the clocks went back from {before} to {after}); taken as the first, {before}"
        )),
    };
    // Gap: the later offset; fold: the earlier (RFC 5545's rule).
    let ts = amb
        .compatible()
        .map_err(|e| format!("{date} {time} in {zone}: {e}"))?;
    let offset = tz.to_offset(ts);
    Ok(Moment {
        unix: ts.as_second(),
        utc: ts.to_string(),
        offset: offset.to_string(),
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historical_and_dst_rules() {
        // British Standard Time: UTC+1 in January 1970.
        let m = local("1970-01-15", "20:00", "Europe/London").unwrap();
        assert_eq!(m.utc, "1970-01-15T19:00:00Z");
        assert!(m.note.is_none());
        // 1.5 h after US clocks went forward.
        let m = local("2024-03-10", "03:30", "America/Los_Angeles").unwrap();
        assert_eq!(
            (m.utc.as_str(), m.offset.as_str()),
            ("2024-03-10T10:30:00Z", "-07")
        );
        // 02:30 didn't happen that night: a note, and the later offset.
        let m = local("2024-03-10", "02:30", "America/Los_Angeles").unwrap();
        assert!(m.note.unwrap().contains("didn't happen"));
        // 01:30 happened twice in November: the first (PDT).
        let m = local("2024-11-03", "01:30", "America/Los_Angeles").unwrap();
        assert_eq!(m.utc, "2024-11-03T08:30:00Z");
        assert!(m.note.unwrap().contains("twice"));
        assert!(local("2024-02-30", "10:00", "Europe/London").is_err());
        assert!(local("2024-06-01", "10:00", "Mars/Olympus").is_err());
    }
}
