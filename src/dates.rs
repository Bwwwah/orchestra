//! Calendar dates from and to a count of days or milliseconds since 1970, and the local time
//! zone (Howard Hinnant's algorithms). The only place that does these conversions.

/// Days since 1970-01-01 of a date (the inverse of `civil`).
pub fn days_from_civil(y: i64, m: impl Into<i64>, d: impl Into<i64>) -> i64 {
    let (m, d) = (m.into(), d.into());
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Days since 1970-01-01 of a "2026-11-18" date, as `local_day` writes it.
pub fn day_index(day: &str) -> Option<i64> {
    let mut parts = day.splitn(3, '-');
    let y = parts.next()?.parse().ok()?;
    let m = parts
        .next()?
        .parse::<u32>()
        .ok()
        .filter(|m| (1..=12).contains(m))?;
    let d = parts
        .next()?
        .parse::<u32>()
        .ok()
        .filter(|d| (1..=31).contains(d))?;
    Some(days_from_civil(y, m, d))
}

/// The local time zone's offset (`date +%z`, read once).
pub fn local_offset_ms() -> i64 {
    static OFF: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| {
        let out = crate::proc::command("date")
            .arg("+%z")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let b = out.as_bytes();
        if b.len() == 5 && (b[0] == b'+' || b[0] == b'-') {
            let v = (out[1..3].parse::<i64>().unwrap_or(0) * 60
                + out[3..5].parse::<i64>().unwrap_or(0))
                * 60_000;
            if b[0] == b'-' { -v } else { v }
        } else {
            0
        }
    })
}

/// Days since 1970-01-01 → (year, month, day).
pub fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The day (since 1970-01-01) of `ms`, in a time zone `offset` ms ahead of UTC.
pub fn day_of(ms: u64, offset: i64) -> i64 {
    (ms as i64).saturating_add(offset).div_euclid(86_400_000)
}

/// "2026-11-18" in local time.
pub fn local_day(ms: u64) -> String {
    let (y, m, d) = civil((ms as i64 + local_offset_ms()).div_euclid(86_400_000));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Local hour (0..23).
pub fn local_hour(ms: u64) -> u8 {
    ((ms as i64 + local_offset_ms()).rem_euclid(86_400_000) / 3_600_000) as u8
}

/// "20261118-1730" in local time.
pub fn local_stamp(ms: u64) -> String {
    let l = ms as i64 + local_offset_ms();
    let (y, m, d) = civil(l.div_euclid(86_400_000));
    let secs = l.rem_euclid(86_400_000) / 1000;
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

pub fn hm(ms: u64) -> String {
    let mins = (ms as i64 + local_offset_ms()).rem_euclid(86_400_000) / 60_000;
    format!("{:02}:{:02}", mins / 60, mins % 60)
}
