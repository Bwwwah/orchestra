//! What a session would cost at API prices, in dollars: an estimate from the tokens read in its
//! conversation file. The output price per million tokens comes from the catalog (`classify`,
//! in cents); the input price is a fifth of it, a cache write costs 1.25 times the input and a
//! cache read a tenth, or less on the latest Claude models (`cache_read_share`). Used next to
//! the subscription percentages for AIs run with an API key.

/// Amounts are kept in micro-dollars (millionths) so that sums stay exact.
pub const MICRO: f64 = 1_000_000.0;

/// The tokens of one exchange, by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_read: u64,
}

/// What a cache read costs, as a share of the input price. A tenth, except on the Claude models
/// listed at https://platform.claude.com/docs/en/models/overview (read on 2026-12-22). Claude
/// Code's aliases (`opus`, `sonnet`, `fable`) are the latest model of their family.
fn cache_read_share(model: &str) -> f64 {
    let name = model.to_lowercase();
    let words: Vec<&str> = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let Some(at) = words
        .iter()
        .position(|w| matches!(*w, "opus" | "sonnet" | "fable"))
    else {
        return 0.1;
    };
    // `claude-opus-5-6`, `claude-opus-5-5[1m]`: the version follows the family.
    let alias = at == 0;
    match (words[at], &words[at + 1..]) {
        ("opus" | "sonnet", ["5", "5" | "6", ..]) => 0.05,
        ("fable", ["5", "1" | "2", ..]) => 0.025,
        ("opus" | "sonnet", [] | ["1m"]) if alias => 0.05,
        ("fable", [] | ["1m"]) if alias => 0.025,
        _ => 0.1,
    }
}

/// Micro-dollars for `c` on the model named `model` (an unknown name counts as intermediate).
pub fn cost_micro(model: &str, c: Counts) -> u64 {
    let (_, out_cents) = crate::catalog::classify(model, "");
    // Dollars per million tokens.
    let out = out_cents as f64 / 100.0;
    let input = out / 5.0;
    let usd = (c.input as f64 * input
        + c.output as f64 * out
        + c.cache_write as f64 * input * 1.25
        + c.cache_read as f64 * input * cache_read_share(model))
        / 1e6;
    (usd * MICRO).round() as u64
}

/// "$0,42", "$12,3", "< $0,01"; nothing for zero.
pub fn dollars(micro: u64) -> String {
    let usd = micro as f64 / MICRO;
    if micro == 0 {
        String::new()
    } else if usd < 0.01 {
        "< $0,01".to_string()
    } else if usd < 10.0 {
        format!("${usd:.2}").replace('.', ",")
    } else {
        format!("${usd:.1}").replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_million_output_tokens_cost_the_output_price() {
        // Opus: 2000 cents per million output tokens.
        let c = Counts {
            output: 1_000_000,
            ..Counts::default()
        };
        assert_eq!(cost_micro("claude-opus-5-5", c), 20_000_000);
    }

    #[test]
    fn a_cache_read_costs_what_its_model_says() {
        for (model, share) in [
            ("claude-opus-5-6", 0.05),
            ("claude-opus-5-5[1m]", 0.05),
            ("claude-sonnet-5-6", 0.05),
            ("global.anthropic.claude-sonnet-5-5", 0.05),
            ("Claude Opus 5.6", 0.05),
            ("claude-fable-5-2", 0.025),
            ("claude-fable-5-1", 0.025),
            // Claude Code's aliases: the latest of each family.
            ("opus", 0.05),
            ("sonnet[1m]", 0.05),
            ("fable", 0.025),
            ("haiku", 0.1),
            // The other Claude models.
            ("claude-haiku-5-5", 0.1),
            ("claude-opus-5", 0.1),
            ("claude-opus-4-6", 0.1),
            ("claude-opus-4-5-20251101", 0.1),
            ("claude-sonnet-4-5-20250929", 0.1),
            ("claude-fable-5", 0.1),
            ("claude-mythos-5-2", 0.1),
            // The other providers, and names nobody knows.
            ("gpt-5-codex", 0.1),
            ("gemini-2.5-pro", 0.1),
            ("claude-opus-9", 0.1),
            ("", 0.1),
        ] {
            assert_eq!(cache_read_share(model), share, "{model}");
        }
    }

    #[test]
    fn cache_reads_follow_the_model_and_writes_are_a_quarter_above_input() {
        let m = "claude-sonnet-5-5"; // output $10, input $2
        let read = Counts {
            cache_read: 1_000_000,
            ..Counts::default()
        };
        let write = Counts {
            cache_write: 1_000_000,
            ..Counts::default()
        };
        assert_eq!(cost_micro(m, read), 100_000);
        assert_eq!(cost_micro("claude-fable-5-2", read), 200_000); // input $8
        assert_eq!(cost_micro("claude-haiku-5-5", read), 10_000); // input $0.10
        assert_eq!(cost_micro("gpt-5-codex", read), 200_000); // input $2
        assert_eq!(cost_micro(m, write), 2_500_000);
    }

    #[test]
    fn amounts_are_written_short() {
        assert_eq!(dollars(0), "");
        assert_eq!(dollars(3_000), "< $0,01");
        assert_eq!(dollars(420_000), "$0,42");
        assert_eq!(dollars(12_340_000), "$12,3");
    }
}
