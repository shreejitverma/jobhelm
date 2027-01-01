//! What a posting says it pays, in its own words.
//!
//! Nothing is converted, rounded, or guessed. An amount counts only when the
//! same clause ties it to pay, by a word such as "salary", or when the clause says
//! little else than an amount for a year or an hour. A range counts only when both
//! ends clearly belong together. Whatever else there is, nothing is shown: no pay
//! is better than a wrong one.

use std::sync::LazyLock;

use regex::{Captures, Regex};

/// Different amounts to show when a posting has one for each place or level.
const SHOWN: usize = 3;
/// Amounts to look at in one posting. Real ones have a few.
const LOOKED_AT: usize = 200;
/// A clause with no more words than these around an amount says little else.
const FEW_WORDS: usize = 3;
/// How much text around an amount can say what it is for, on each side.
const NEARBY: usize = 300;

/// Expands to a pattern that is checked by a test, so it is always there.
macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new($text).ok());
    };
}

const CURRENCY_BEFORE: &str = r"(?: (?:US|CA|AU|NZ|HK|SG|[CAS])?\$ | [£€¥₹] | (?-u:\b)(?:USD|GBP|EUR|CHF|CAD|AUD|NZD|SGD|INR|SEK|NOK|DKK|PLN|AED|ZAR|Rs\.?) )";
const CURRENCY_AFTER: &str =
    r"(?: € | (?:USD|GBP|EUR|CHF|CAD|AUD|NZD|SGD|INR|SEK|NOK|DKK|PLN|AED|ZAR|kr|zł)(?-u:\b) )";
const NUMBER: &str = r"\d{1,12}(?:[.,'’]\d{1,6}){0,5}(?:[\ \u{a0}]\d{3}){0,4}(?i:k(?-u:\b))?";
const PERIOD: &str = r"[\ \u{a0}]? (?i:
    (?: per | an? | each | / | p/ ) [\ \u{a0}]? (?: (?P<long> year | annum | hour | yr | hr | h ) | month | week | day | shift | session | mth | wk )(?-u:\b)
    | (?P<short> annually | yearly | hourly | p\.a\.? | p\.h\.? | pa(?-u:\b) | ph(?-u:\b) ) | monthly | weekly | daily | pcm(?-u:\b) )";

/// One amount, or two with "to" or a dash between them.
static AMOUNT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let space = r"[\ \u{a0}]?";
    let to = r"(?: [-–—] | to | bis | (?P<and> and ) )";
    Regex::new(&format!(
        r"(?x)
        (?P<between> (?i: between ) [\ \u{{a0}}] )?
        (?: {CURRENCY_BEFORE} {space} (?P<a> {NUMBER} ) (?: {space} {CURRENCY_AFTER} )?
          | (?-u:\b) (?P<b> {NUMBER} ) (?: {space} {CURRENCY_AFTER} | (?P<bare>) ) )
        (?: {space} {to} {space} {CURRENCY_BEFORE}? {space}
            (?P<second> {NUMBER} ) (?P<last> {space} {CURRENCY_AFTER} )? )?
        (?P<period> {PERIOD} )?"
    ))
    .ok()
});
pattern!(
    TOO_BIG,
    r"^(?i)[\s\u{a0}]?(?:m|mm|mn|bn|b|t|million|billion|trillion|crores?)(?-u:\b)"
);
pattern!(
    ENDS,
    r"^(?i)(?:$|[.,;:!)\]\n\r]|\s+(?:$|[-–—(]|(?:depending|plus|dependent|based|base|salary|gross|and|with|pro|doe)(?-u:\b)))"
);
pattern!(
    ABOUT_PAY,
    r"(?i)(?-u:\b)(?:salar(?:y|ies)|compensation|wages?|remuneration|you(?:['’]ll| will) earn|ote|(?:hourly|daily|day|pay|base) rate|rate of pay|base pay|pay(?: band \w+| range| scale| is)?:?\s*(?:from\s*)?[£€$¥₹\d]|pay (?:band|range|scale)|gehalt|salaire)"
);
pattern!(
    ABOUT_OTHER_MONEY,
    r"(?i)(?-u:\b)(?:raised|funding|funded|revenue|turnover|valuation|valued|investors?|invest(?:ed|ment)|budgets?|sales|assets|sav(?:e|es|ings)|stipend|allowances?|reimburse\w*|vouchers?|bonus(?:es)?|401|donat\w+|grants?|referral|insurance|cover|discount|contribution|equipment|learning|training|wellness|fees?|prizes?|customers?|clients?|members?(?:hips?)?|costs?|charges?|prices?|plans?|orders?|rent|towards?)(?-u:\b)"
);

/// What the posting pays, exactly as written. `None` when it does not say.
pub(crate) fn stated_pay(text: &str) -> Option<String> {
    let amount = AMOUNT.as_ref()?;
    let mut found: Vec<&str> = Vec::new();
    // A number without a currency is none. The last end can have it for both.
    let has_currency = |captures: &Captures<'_>| {
        captures.name("bare").is_none() || captures.name("last").is_some()
    };
    let amounts = amount.captures_iter(text).filter(has_currency);
    for captures in amounts.take(LOOKED_AT) {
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
    let first = captures.name("a").or(captures.name("b"))?;
    let start = captures
        .name("between")
        .map_or(whole.start(), |word| word.end());
    let mut end = whole.end();
    if TOO_BIG.as_ref()?.is_match(&text[end..]) {
        return None;
    }
    let mut period = captures.name("period");
    if let Some(second) = captures.name("second") {
        let is_list = captures.name("and").is_some() && captures.name("between").is_none();
        let is_closed = period.is_some()
            || captures.name("last").is_some()
            || ENDS.as_ref()?.is_match(&text[second.end()..]);
        // "£28,000 and 28 days holiday" is an amount, and then something else.
        if is_list && captures.name("bare").is_none() {
            let space = text[first.end()..second.start()].rfind("and")?;
            end = first.end() + text[first.end()..first.end() + space].trim_end().len();
            period = None;
        } else if is_list || !is_closed || !is_range(first.as_str(), second.as_str()) {
            return None;
        }
    }
    let (before, after) = clause_around(text, start, end);
    let about = |pattern: &Regex| pattern.is_match(before) || pattern.is_match(after);
    if about(ABOUT_OTHER_MONEY.as_ref()?) {
        return None;
    }
    let says_pay = ABOUT_PAY
        .as_ref()?
        .is_match(&text[start - before.len()..end + after.len()]);
    let words = before.split_whitespace().count() + after.split_whitespace().count();
    let is_rate = period.is_some()
        && (captures.name("long").is_some() || captures.name("short").is_some())
        && words <= FEW_WORDS;
    (says_pay || is_rate).then(|| text[start..end].trim())
}

/// True when two numbers can be the ends of one range: the second is larger, and
/// not by far. In "50-60k", both are thousands.
fn is_range(first: &str, second: &str) -> bool {
    let value = |text: &str| -> Option<f64> {
        let digits = text.trim_end_matches(['k', 'K']);
        let (whole, cents) = match digits.rfind(['.', ',']) {
            Some(at) if digits.len() - at <= 3 => (&digits[..at], &digits[at + 1..]),
            _ => (digits, ""),
        };
        let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
        format!("{whole}.{cents}0").parse().ok()
    };
    let in_thousands = |text: &str| text.ends_with(['k', 'K']);
    let (Some(mut low), Some(mut high)) = (value(first), value(second)) else {
        return false;
    };
    if in_thousands(first) && !in_thousands(second) && high >= 1000.0 {
        low *= 1000.0;
    }
    if in_thousands(second) && !in_thousands(first) && low >= 1000.0 {
        high *= 1000.0;
    }
    (low..=low * 5.0).contains(&high)
}

/// What the clause that holds `start..end` says before and after it. Of a very long
/// one, only what is near.
///
/// Anyone can publish a posting, so nothing here may look at the whole text for
/// every amount in it.
fn clause_around(text: &str, start: usize, end: usize) -> (&str, &str) {
    const MARKS: [&str; 9] = [
        "\n", ". ", "! ", "? ", "; ", ", ", " plus ", " and ", " with ",
    ];
    let first = text.floor_char_boundary(start.saturating_sub(NEARBY));
    let last = text.ceil_char_boundary((end + NEARBY).min(text.len()));
    let (before, after) = (&text[first..start], &text[end..last]);
    let from = MARKS
        .iter()
        .filter_map(|mark| before.rfind(mark).map(|at| at + mark.len()))
        .max()
        .unwrap_or(0);
    let to = MARKS
        .iter()
        .filter_map(|mark| after.find(mark))
        .min()
        .unwrap_or(after.len());
    (&before[from..], &after[..to])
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
            (
                "40,000 - 50,000 USD per year",
                "40,000 - 50,000 USD per year",
            ),
            ("Salary 50-60k EUR", "50-60k EUR"),
            ("Salary between £20,000 and £30,000", "£20,000 and £30,000"),
            ("Salary: £28,000 and 28 days holiday", "£28,000"),
            (
                "Salary: £30,000 per year, plus a £500 bonus",
                "£30,000 per year",
            ),
            ("Salary: $4,000 per month", "$4,000 per month"),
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
            "$20 - 40 hours per week",
            "Salary $20 - 40 hours per week",
            "£25,000 - 12 month fixed term",
            "Salary: £25,000 - 12 month fixed term",
            "$80,000 and 401k",
            "Band 5 - 29,970 USD per year",
            "$100 per month for your gym membership",
            "We pay $100 per month towards your gym",
            "Our plans start at $10 per month",
            "We process $5,000 per day in orders",
            "You will look after a shop that makes $500,000 per year",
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
