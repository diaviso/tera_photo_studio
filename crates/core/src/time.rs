//! Dates UTC au format du contrat, sans dépendance.

use std::time::{SystemTime, UNIX_EPOCH};

use tp_protocol::common::{PhotoDate, Timestamp};

pub fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// `2026-12-24T08:15:30.123Z`. Calendrier grégorien, algorithme de Howard Hinnant.
pub fn text(ms: i64) -> Timestamp {
    let (days, rest) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, (mp + 2) % 12 + 1);
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, s) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60);
    Timestamp(format!(
        "{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}.{:03}Z",
        rest % 1000
    ))
}

/// Heure d'un appareil photo, comptée comme si elle était en temps universel.
pub fn photo_ms(date: &PhotoDate) -> Option<i64> {
    let number = |r: std::ops::Range<usize>| date.0.get(r)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (h, m, s) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((((days * 24 + h) * 60 + m) * 60 + s) * 1000)
}

pub fn photo_date(ms: i64) -> PhotoDate {
    PhotoDate(text(ms).0.chars().take(19).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        for (ms, want) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (951_782_400_123, "2000-02-29T00:00:00.123Z"),
            (1_798_100_130_000, "2026-12-24T08:15:30.000Z"),
            (4_102_444_799_999, "2099-12-31T23:59:59.999Z"),
        ] {
            assert_eq!(text(ms).0, want);
            assert_eq!(photo_ms(&photo_date(ms)), Some(ms / 1000 * 1000));
        }
        let old = PhotoDate("1903-12-17T10:35:00".into());
        assert_eq!(photo_ms(&old).map(photo_date), Some(old));
    }
}
