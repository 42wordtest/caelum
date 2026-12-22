//! Pure value formatters for the Statistics screen.
use caelum_protocol::StatsTokens;

pub(super) fn model_name(id: &str) -> String {
    let slug = id.rsplit('/').next().unwrap_or(id);
    let family = match slug.split('-').next() {
        Some("gpt") => "GPT",
        Some("claude") => "Claude",
        Some("gemini") => "Gemini",
        Some("grok") => "Grok",
        Some("deepseek") => "DeepSeek",
        _ => return id.to_owned(),
    };
    let mut name = family.to_owned();
    let mut version = false;
    for part in slug.split('-').skip(1).filter(|part| !part.is_empty()) {
        let digit = part.len() == 1 && part.as_bytes()[0].is_ascii_digit();
        name.push(if version && digit { '.' } else { ' ' });
        version = digit;
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            name.push(first.to_ascii_uppercase());
            name.push_str(chars.as_str());
        }
    }
    name
}

pub(super) fn token_total(tokens: &StatsTokens) -> f64 {
    tokens.input + tokens.output + tokens.reasoning + tokens.cache.read + tokens.cache.write
}

pub(super) fn cost(usd: f64, unknown: u64, count: u64) -> String {
    if unknown > 0 && unknown == count && usd == 0. {
        "—".into()
    } else if unknown > 0 {
        format!("${usd:.2}+")
    } else {
        format!("${usd:.2}")
    }
}

pub(super) fn compact(n: f64) -> String {
    if n >= 1e9 {
        format!("{:.1}B", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.1}M", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.1}K", n / 1e3)
    } else {
        format!("{n:.0}")
    }
}
