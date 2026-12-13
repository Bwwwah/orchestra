//! The subscription's own limit: its message, and when it resets.

use super::*;

/// Whether a message of Claude Code says the subscription's limit is reached ("Claude AI
/// usage limit reached|…", "5-hour limit reached ∙ resets 3pm", "You've hit your limit ·
/// resets 3pm (Europe/Paris)", "Weekly limit reached ∙ resets Nov 24, 3pm"…).
pub fn is_limit_message(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("limit reached")
        || t.contains("hit your limit")
        || t.contains("reached your usage limit")
        || t.contains("usage limit")
        // Antigravity CLI (Google's quota) and Mistral Vibe (the API's rate limit).
        || t.contains("quota exceeded")
        // GitHub Copilot CLI: « You've hit your rate limit », « …your weekly rate limit »,
        // and its plan's budget used up (« Plan: 100% used »).
        || t.contains("hit your rate limit")
        || t.contains("hit your session rate limit")
        || t.contains("reached your weekly rate limit")
        || t.contains("100% used")
        || t.contains("resource_exhausted")
        || t.contains("rate limit exceeded")
}

/// When the limit of such a message resets (ms), read from the message: the time stamp of
/// the old form (`…|1763650800`), or "resets 3pm" / "resets 3:30pm" / "resets 15:00" /
/// "resets Nov 24, 3pm" in local time. None: no time in it.
pub fn limit_reset(text: &str, now: u64) -> Option<u64> {
    if let Some((_, tail)) = text.rsplit_once('|') {
        let digits: String = tail
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(secs) = digits.parse::<u64>() {
            // Seconds or milliseconds.
            return Some(if secs > 100_000_000_000 {
                secs
            } else {
                secs * 1000
            });
        }
    }
    let lower = text.to_lowercase();
    let at = lower.find("resets")? + "resets".len();
    let rest = lower[at..].trim_start_matches([' ', ':']).to_string();
    let rest = rest.strip_prefix("at ").unwrap_or(&rest);
    // A date first, for the weekly limit: "nov 24, 3pm".
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let mut date: Option<(u32, u32)> = None;
    let mut rest = rest;
    if let Some(m) = MONTHS.iter().position(|m| rest.starts_with(m)) {
        let after = rest
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .trim_start();
        let day: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        let d: u32 = day.parse().ok()?;
        date = Some((m as u32 + 1, d));
        rest = after[day.len()..].trim_start_matches([',', ' ']);
        rest = rest.strip_prefix("at ").unwrap_or(rest);
    }
    let hour: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let mut h: u32 = hour.parse().ok()?;
    let mut tail = &rest[hour.len()..];
    let mut min = 0u32;
    if let Some(t) = tail.strip_prefix(':').or_else(|| tail.strip_prefix('h')) {
        let mm: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        min = if mm.is_empty() { 0 } else { mm.parse().ok()? };
        tail = &t[mm.len()..];
    }
    let tail = tail.trim_start();
    if tail.starts_with("pm") && h < 12 {
        h += 12;
    } else if tail.starts_with("am") && h == 12 {
        h = 0;
    }
    if h > 23 || min > 59 {
        return None;
    }
    let off = local_offset_ms();
    let local_now = now as i64 + off;
    let today = local_now.div_euclid(86_400_000);
    let in_day = (h as i64 * 60 + min as i64) * 60_000;
    let local = match date {
        Some((m, d)) => {
            let (y, _, _) = civil(today);
            let mut t = days_from_civil(y, m, d) * 86_400_000 + in_day;
            if t <= local_now {
                t = days_from_civil(y + 1, m, d) * 86_400_000 + in_day;
            }
            t
        }
        None => {
            let t = today * 86_400_000 + in_day;
            // An hour of the last hour: the reset is just due and not seen yet (the hour is
            // rounded, or the quota lags behind it). Try again soon, not tomorrow.
            if t <= local_now && local_now - t < 3_600_000 {
                local_now + 5 * 60_000
            } else if t <= local_now {
                t + 86_400_000
            } else {
                t
            }
        }
    };
    u64::try_from(local - off).ok()
}
