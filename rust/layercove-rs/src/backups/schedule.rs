use chrono::{DateTime, Duration, DurationRound, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

pub(super) fn local_run(now: DateTime<Utc>, schedule: &str, time: &str, tz: Tz) -> DateTime<Utc> {
    if schedule == "hourly" {
        return now.duration_trunc(Duration::hours(1)).unwrap_or(now) + Duration::hours(1);
    }
    let time = NaiveTime::parse_from_str(time.trim(), "%H:%M")
        .unwrap_or_else(|_| NaiveTime::from_hms_opt(3, 0, 0).expect("03:00 is a valid time"));
    let mut local = now.with_timezone(&tz).date_naive().and_time(time);
    // Python used fold=0: choose the earlier occurrence and, in a gap, retain
    // the offset from before the clock change (02:30 becomes 03:30).
    let to_utc = |wall: chrono::NaiveDateTime| {
        for hours in 0..=24 {
            let delta = Duration::hours(hours);
            if let Some(dt) = tz.from_local_datetime(&(wall - delta)).earliest() {
                return dt.with_timezone(&Utc) + delta;
            }
        }
        wall.and_utc()
    };
    if to_utc(local) <= now {
        local += Duration::days(1);
    }
    if schedule == "weekly" {
        local += Duration::weeks(1);
    }
    to_utc(local)
}

pub(super) fn git_run(schedule: &str) -> DateTime<Utc> {
    Utc::now()
        + match schedule {
            "hourly" => Duration::hours(1),
            "weekly" => Duration::weeks(1),
            _ => Duration::days(1),
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Wall time must advance across DST gaps, and must not run twice in a fold.
    #[test]
    fn local_schedule_handles_dst_and_preserves_weekly_offset() {
        let next = |date: &str, schedule: &str, time: &str| {
            local_run(
                date.parse().unwrap(),
                schedule,
                time,
                chrono_tz::Europe::Berlin,
            )
            .to_rfc3339()
        };
        assert_eq!(
            next("2026-03-29T00:30:00Z", "daily", "02:30"),
            "2026-03-29T01:30:00+00:00"
        );
        assert_eq!(
            next("2026-10-24T23:59:00Z", "daily", "02:30"),
            "2026-10-25T00:30:00+00:00"
        );
        assert_eq!(
            next("2026-10-25T01:10:00Z", "daily", "02:30"),
            "2026-10-26T01:30:00+00:00"
        );
        assert_eq!(
            next("2026-04-12T02:00:00Z", "weekly", "03:00"),
            "2026-04-20T01:00:00+00:00"
        );
        assert_eq!(
            next("2026-04-12T02:15:00Z", "hourly", "03:00"),
            "2026-04-12T03:00:00+00:00"
        );
    }
}
