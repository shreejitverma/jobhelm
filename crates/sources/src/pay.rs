//! Writes published pay in plain words, without changing what it says.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::text::{one_line, start};

/// The longest pay text kept. A few employers list a range for every region.
const MAX_CHARS: usize = 400;

/// "USD 80,000 to 100,000 a year". Each part appears only when it was
/// published, and nothing is written without an amount.
pub(crate) fn range(
    currency: Option<&str>,
    low: Option<f64>,
    high: Option<f64>,
    period: Option<&str>,
) -> Option<String> {
    let real = |amount: &f64| amount.is_finite() && *amount > 0.0 && *amount < 1e12;
    let (low, high) = (low.filter(real), high.filter(real));
    // 17.75 to 19 is written 17.75 to 19.00.
    let whole = [low, high]
        .into_iter()
        .flatten()
        .all(|amount| amount.fract() == 0.0);
    let write = |amount: f64| grouped(amount, whole);
    let amounts = match (low, high) {
        (Some(low), Some(high)) if (high - low).abs() < 0.005 => write(low),
        (Some(low), Some(high)) => format!("{} to {}", write(low), write(high)),
        (Some(low), None) => format!("from {}", write(low)),
        (None, Some(high)) => format!("up to {}", write(high)),
        (None, None) => return None,
    };
    let currency = one_line(currency.unwrap_or_default());
    let amounts = match amounts.split_once(' ') {
        _ if currency.is_empty() => amounts,
        // "up to USD 50,000", but "USD 40,000 to 50,000".
        Some((word @ ("from" | "up"), _)) => {
            let word = if word == "up" { "up to" } else { word };
            amounts.replacen(word, &format!("{word} {currency}"), 1)
        }
        _ => format!("{currency} {amounts}"),
    };
    Some(amounts + &period_words(period.unwrap_or_default()))
}

/// Several ranges as one text, each with what its employer calls it.
pub(crate) fn labelled(
    ranges: impl IntoIterator<Item = (Option<String>, String)>,
) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for (label, range) in ranges {
        let label = one_line(label.as_deref().unwrap_or_default());
        let label = label.trim_end_matches([':', ' ']);
        // A label such as "Pay range" says nothing that the amount does not.
        let plain = [
            "",
            "pay",
            "pay range",
            "salary",
            "salary range",
            "compensation",
        ];
        let part = if plain.contains(&label.to_lowercase().as_str()) {
            range
        } else {
            format!("{label}: {range}")
        };
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    as_written(&parts.join("; "))
}

/// Pay that the source publishes as text, when it holds a figure.
pub(crate) fn as_written(text: &str) -> Option<String> {
    let text = one_line(text);
    text.contains(|c: char| c.is_ascii_digit()).then(|| {
        let kept = start(&text, MAX_CHARS);
        if kept.len() < text.len() {
            format!("{}...", kept.trim_end())
        } else {
            text.clone()
        }
    })
}

/// " a year" for `yearly`, `per-year-salary`, or `1 YEAR`. Another period is
/// written as it was given, and a missing one is not guessed.
fn period_words(period: &str) -> String {
    let period = one_line(period).to_lowercase().replace(['-', '_'], " ");
    let unit = period.trim_start_matches("per ").trim_start_matches("1 ");
    let unit = unit.trim_end_matches(" salary").trim_end_matches(" wage");
    match unit {
        "" | "none" => String::new(),
        "year" | "yearly" | "annual" | "annually" => " a year".to_owned(),
        "month" | "monthly" => " a month".to_owned(),
        "week" | "weekly" => " a week".to_owned(),
        "day" | "daily" => " a day".to_owned(),
        "hour" | "hourly" => " an hour".to_owned(),
        other => format!(", {other}"),
    }
}

fn grouped(amount: f64, whole: bool) -> String {
    let text = format!("{amount:.2}");
    let (units, cents) = text.split_once('.').unwrap_or((&text, "00"));
    let mut out = String::new();
    for (i, digit) in units.chars().enumerate() {
        if i > 0 && (units.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    if !whole {
        out.push('.');
        out.push_str(cents);
    }
    out
}

/// Reads a pay field, or nothing when it has an unexpected shape: that must not
/// cost the whole posting.
pub(crate) fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(deserializer)?).ok())
}

/// Reads an amount that is a number in some answers and text in others. One
/// that is neither counts as not published.
pub(crate) fn amount<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pay_is_written_as_published() {
        for (currency, low, high, period, want) in [
            (
                Some("USD"),
                Some(80_000.0),
                Some(100_000.0),
                Some("yearly"),
                Some("USD 80,000 to 100,000 a year"),
            ),
            (
                Some("USD"),
                Some(28.0),
                Some(28.0),
                Some("1 HOUR"),
                Some("USD 28 an hour"),
            ),
            (
                Some("CAD"),
                Some(17.75),
                Some(19.0),
                Some("per-hour-wage"),
                Some("CAD 17.75 to 19.00 an hour"),
            ),
            (
                Some("MXN"),
                Some(20_000.0),
                Some(23_000.0),
                Some("per-month-salary"),
                Some("MXN 20,000 to 23,000 a month"),
            ),
            (
                Some("KRW"),
                Some(126_493_415.0),
                None,
                Some("1 YEAR"),
                Some("from KRW 126,493,415 a year"),
            ),
            (
                Some("EUR"),
                None,
                Some(950.5),
                Some("week"),
                Some("up to EUR 950.50 a week"),
            ),
            (
                Some("EUR"),
                Some(0.0),
                Some(950.0),
                Some("day"),
                Some("up to EUR 950 a day"),
            ),
            // A missing period or currency is not filled in.
            (
                Some("GBP"),
                Some(30_000.0),
                Some(35_000.0),
                None,
                Some("GBP 30,000 to 35,000"),
            ),
            (
                Some("GBP"),
                Some(999.0),
                None,
                Some("NONE"),
                Some("from GBP 999"),
            ),
            (
                None,
                Some(100.0),
                Some(1_000.0),
                Some("day"),
                Some("100 to 1,000 a day"),
            ),
            // An unusual period is kept as it is.
            (
                Some("USD"),
                Some(5_000.0),
                Some(5_000.0),
                Some("one-time"),
                Some("USD 5,000, one time"),
            ),
            (
                Some("USD"),
                Some(2_000.0),
                Some(2_000.0),
                Some("2 WEEK"),
                Some("USD 2,000, 2 week"),
            ),
            (Some("USD"), None, None, Some("year"), None),
            (Some("USD"), Some(0.0), Some(0.0), Some("year"), None),
            (Some("USD"), Some(f64::NAN), Some(-5.0), None, None),
        ] {
            assert_eq!(range(currency, low, high, period).as_deref(), want);
        }
    }

    #[test]
    fn several_ranges_keep_their_labels() {
        let range = |label: &str, text: &str| (Some(label.to_owned()), text.to_owned());
        assert_eq!(
            labelled([
                range("Zone 1:", "USD 5"),
                range("Zone 2 ", "USD 4"),
                range("Zone 1:", "USD 5")
            ])
            .as_deref(),
            Some("Zone 1: USD 5; Zone 2: USD 4")
        );
        assert_eq!(
            labelled([range("Pay Range", "USD 5")]).as_deref(),
            Some("USD 5")
        );
        assert_eq!(labelled([]), None);
        let long = labelled((0..100).map(|i| range(&format!("Zone {i}"), "USD 5"))).unwrap();
        assert!(long.ends_with("...") && long.chars().count() <= MAX_CHARS + 3);
    }

    #[test]
    fn text_without_a_figure_is_not_pay() {
        assert_eq!(
            as_written("  $75k -\n$95k ").as_deref(),
            Some("$75k - $95k")
        );
        assert_eq!(as_written("Competitive"), None);
        assert_eq!(as_written(""), None);
    }
}
