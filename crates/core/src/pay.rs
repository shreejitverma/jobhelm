//! What a posting says it pays, in its own words.
//!
//! Nothing is converted, rounded, or guessed. An amount counts only when the
//! text ties it to pay: by a period, as in "£14.50 an hour", or by a word such
//! as "salary" in the same sentence. Money about anything else, such as
//! funding or a travel allowance, is left out.

use std::sync::LazyLock;

use regex::{Captures, Regex};

/// Different amounts to show when a posting has one for each place or level.
const SHOWN: usize = 3;
/// Amounts to look at in one posting. Real ones have a few.
const LOOKED_AT: usize = 200;
/// How much text around an amount can say what it is for, on each side.
const NEARBY: usize = 300;

/// Expands to a pattern that is checked by a test, so it is always there.
macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new($text).ok());
    };
}

pattern!(
    AMOUNT,
    r"(?x)
    (?P<money>
        (?: (?P<before> (?:US|CA|AU|NZ|HK|SG|[CAS])?\$ | [£€¥₹] | (?-u:\b)(?:USD|GBP|EUR|CHF|CAD|AUD|NZD|SGD|INR|SEK|NOK|DKK|PLN|AED|ZAR|Rs\.?) )
            [\ \u{a0}]? \d{1,12}(?:[.,'’]\d{1,6}){0,5}(?:[\ \u{a0}]\d{3}){0,4} (?i:k(?-u:\b))?
          | (?-u:\b)\d{1,12}(?:[.,'’]\d{1,6}){0,5}(?:[\ \u{a0}]\d{3}){0,4} (?i:k(?-u:\b))? [\ \u{a0}]? (?: € | (?:USD|GBP|EUR|CHF|CAD|AUD|NZD|SGD|INR|SEK|NOK|DKK|PLN|AED|ZAR|kr|zł)(?-u:\b) ) )
        (?: [\ \u{a0}]? (?: [-–—] | to | and | bis ) [\ \u{a0}]?
            (?: (?:US|CA|AU|NZ|HK|SG|[CAS])?\$ | [£€¥₹] | (?:USD|GBP|EUR|CHF|CAD|AUD|NZD|SGD|INR|SEK|NOK|DKK|PLN|AED|ZAR|Rs\.?) )?
            [\ \u{a0}]? \d{1,12}(?:[.,'’]\d{1,6}){0,5}(?:[\ \u{a0}]\d{3}){0,4} (?i:k(?-u:\b))? (?: [\ \u{a0}]? (?: € | (?:USD|GBP|EUR|CHF|CAD|AUD|NZD|SGD|INR|SEK|NOK|DKK|PLN|AED|ZAR|kr|zł)(?-u:\b) ) )? )?
    )
    (?P<period>
        [\ \u{a0}]? (?i: (?: per | an? | each | / | p/ ) [\ \u{a0}]? (?: year | annum | month | week | day | hour | shift | session | yr | mth | wk | hr | h )(?-u:\b)
        | annually | yearly | monthly | weekly | hourly | daily | p\.a\.? | p\.h\.? | pa(?-u:\b) | ph(?-u:\b) | pcm(?-u:\b) )
    )?"
);
pattern!(
    TOO_BIG,
    r"^(?i)[\s\u{a0}]?(?:m|mm|mn|bn|b|t|million|billion|trillion|crores?)(?-u:\b)"
);
pattern!(
    ABOUT_PAY,
    r"(?i)(?-u:\b)(?:salar(?:y|ies)|pay|paid|compensation|wages?|remuneration|earn(?:s|ings)?|ote|base|hourly rate|day rate|pay rate|rate of pay|gehalt|salaire|band \w+|grade \w+)(?-u:\b)"
);
pattern!(
    ABOUT_OTHER_MONEY,
    r"(?i)(?-u:\b)(?:raised|funding|funded|revenue|turnover|valuation|valued|investors?|invest(?:ed|ment)|budgets?|sales|assets|savings|stipend|allowances?|reimburse\w*|vouchers?|bonus(?:es)?|401|donat\w+|grants?|referral|insurance|cover|discount|contribution|equipment|learning|training|wellness|fees?|prizes?|customers?)(?-u:\b)"
);

/// What the posting pays, exactly as written. `None` when it does not say.
pub(crate) fn stated_pay(text: &str) -> Option<String> {
    let amount = AMOUNT.as_ref()?;
    let mut found: Vec<&str> = Vec::new();
    for captures in amount.captures_iter(text).take(LOOKED_AT) {
        let Some(words) = pay_in(text, &captures) else {
            continue;
        };
        if !found.contains(&words) {
            found.push(words);
        }
    }
    if found.is_empty() {
        return None;
    }
    let more = found.len() > SHOWN;
    found.truncate(SHOWN);
    let mut pay = found.join("; ");
    if more {
        pay.push_str("; and more");
    }
    Some(pay)
}

/// The words of one amount, when it is about pay.
fn pay_in<'a>(text: &'a str, captures: &Captures<'a>) -> Option<&'a str> {
    let whole = captures.get(0)?;
    if TOO_BIG.as_ref()?.is_match(&text[whole.end()..]) {
        return None;
    }
    let sentence = sentence_around(text, whole.start(), whole.end());
    let about_pay = ABOUT_PAY.as_ref()?.is_match(sentence);
    let about_other = ABOUT_OTHER_MONEY.as_ref()?.is_match(sentence);
    let has_period = captures.name("period").is_some();
    let is_pay = if has_period {
        about_pay || !about_other
    } else {
        about_pay && !about_other
    };
    is_pay.then(|| whole.as_str().trim())
}

/// The line, or the sentence in it, that holds `start..end`. Of a very long one,
/// only what is near.
///
/// Anyone can publish a posting, so nothing here may look at the whole text for
/// every amount in it.
fn sentence_around(text: &str, start: usize, end: usize) -> &str {
    const MARKS: [&str; 4] = [". ", "! ", "? ", "; "];
    let first = text.floor_char_boundary(start.saturating_sub(NEARBY));
    let last = text.ceil_char_boundary((end + NEARBY).min(text.len()));
    let (text, start, end) = (&text[first..last], start - first, end - first);
    let line_start = text[..start].rfind('\n').map_or(0, |at| at + 1);
    let line_end = text[end..].find('\n').map_or(text.len(), |at| end + at);
    let from = MARKS
        .iter()
        .filter_map(|mark| text[line_start..start].rfind(mark).map(|at| at + 2))
        .max()
        .unwrap_or(0);
    let to = MARKS
        .iter()
        .filter_map(|mark| text[end..line_end].find(mark))
        .min()
        .map_or(line_end, |at| end + at);
    &text[line_start + from..to]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pay_is_found_exactly_as_written() {
        for (text, pay) in [
            (
                "Salary: £28,000 - £32,000 per year",
                "£28,000 - £32,000 per year",
            ),
            ("We pay $24.50 an hour.", "$24.50 an hour"),
            ("$120k–$150k base salary", "$120k–$150k"),
            ("Pay: €45.000 to €52.000", "€45.000 to €52.000"),
            ("45 000 EUR per year", "45 000 EUR per year"),
            ("Hourly rate £14.50/hour plus tips", "£14.50/hour"),
            (
                "CA$90,000 - CA$110,000 annually",
                "CA$90,000 - CA$110,000 annually",
            ),
            (
                "The salary range is $85,000 to $95,000 USD.",
                "$85,000 to $95,000 USD",
            ),
            ("Band 5, £29,970 p.a.", "£29,970 p.a."),
            ("Pay band 5 £29,970", "£29,970"),
            ("Gehalt: 45.000 € bis 52.000 €", "45.000 € bis 52.000 €"),
            ("You will earn 32,000 kr monthly", "32,000 kr monthly"),
            ("USD 60,000 per annum", "USD 60,000 per annum"),
            (
                "London: £40,000 per year\nLeeds: £35,000 per year",
                "£40,000 per year; £35,000 per year",
            ),
        ] {
            assert_eq!(stated_pay(text).as_deref(), Some(pay), "{text}");
        }
    }

    #[test]
    fn other_money_is_not_pay() {
        for text in [
            "",
            "Competitive salary",
            "We raised $50 million from investors",
            "We pay out $2bn to sellers each year",
            "A $500 learning budget per year",
            "Manage a budget of £200,000 per year",
            "£1,000 referral bonus",
            "Our customers save $40 per month",
            "Salary plus a $3,000 signing bonus",
            "Team of 30, 5 per shift",
            "401k and health cover",
            "Tickets cost £12",
        ] {
            assert_eq!(stated_pay(text), None, "{text}");
        }
    }

    #[test]
    fn many_amounts_are_cut_short_and_say_so() {
        let text = (1..=5)
            .map(|n| format!("Salary in city {n}: £{n}0,000 per year"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            stated_pay(&text).unwrap(),
            "£10,000 per year; £20,000 per year; £30,000 per year; and more"
        );
    }

    /// Each of these took from seconds to minutes for 60,000 letters once.
    #[test]
    fn a_hostile_posting_takes_no_time() {
        for part in [
            "$1 ",
            "\u{e9}$1 ",
            "1 111 ",
            "1.1",
            "$1.1,1'",
            "$1 to ",
            "1 000 000 EU ",
            "salary ",
            "$1 per ",
            "9",
            "\u{a0}$",
        ] {
            let text = format!("\u{e9}{}", part.repeat(60_000 / part.len()));
            let started = std::time::Instant::now();
            let _ = stated_pay(&text);
            // Far more than it takes, also without optimizing and on a busy computer.
            assert!(
                started.elapsed().as_secs() < 3,
                "{part:?}: {:?}",
                started.elapsed()
            );
        }
    }

    #[test]
    fn strange_text_is_read_without_trouble() {
        for text in [
            "£",
            "£,",
            "£9",
            "€€€ per hour",
            "$1.",
            "salary £1\u{301}0 per hour. ",
        ] {
            let _ = stated_pay(text);
        }
    }
}
