//! A rough cost of reviewing code with an AI, shown before it is launched. Counted in
//! tokens, not money: prices and plans differ from one AI to the next.

/// Tokens of one line of code, on average.
const TOKENS_PER_LINE: usize = 12;

/// What every review costs whatever the size: the instructions, the measures, the answer.
const FIXED: usize = 25_000;

/// The AI reads some files more than once and searches around: the high estimate.
const HIGH_FACTOR: usize = 3;

/// The tokens a review of `lines` lines of code may take: from reading it once to
/// reading it about three times.
pub fn tokens(lines: usize) -> (usize, usize) {
    let read = lines * TOKENS_PER_LINE;
    (FIXED + read, FIXED + read * HIGH_FACTOR)
}

/// A count in few characters: `850`, `12k`, `1.4M`.
pub fn short(n: usize) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{}k", (n + 500) / 1000)
    } else if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

/// `low–high` of a review of `lines` lines, as shown.
pub fn range(lines: usize) -> String {
    let (low, high) = tokens(lines);
    format!("{}–{}", short(low), short(high))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_with_the_size() {
        let (l0, h0) = tokens(0);
        assert_eq!((l0, h0), (FIXED, FIXED));
        let (l, h) = tokens(10_000);
        assert_eq!(l, 25_000 + 120_000);
        assert_eq!(h, 25_000 + 360_000);
        assert!(h > l);
    }

    #[test]
    fn counts_are_short() {
        assert_eq!(short(850), "850");
        assert_eq!(short(1_500), "1.5k");
        assert_eq!(short(145_000), "145k");
        assert_eq!(short(1_400_000), "1.4M");
    }

    #[test]
    fn range_reads_low_then_high() {
        assert_eq!(range(10_000), "145k–385k");
    }
}
