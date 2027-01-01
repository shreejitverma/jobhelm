//! Regular expressions, compiled once. The engine runs in linear time on any input.

use regex::Regex;
use std::sync::LazyLock;

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| unreachable!("a fixed pattern is invalid: {error}"))
}

macro_rules! patterns {
    ($($name:ident = $pattern:expr;)*) => {
        $(pub(super) static $name: LazyLock<Regex> = LazyLock::new(|| compile($pattern));)*
        #[cfg(test)]
        const ALL: &[&LazyLock<Regex>] = &[$(&$name),*];
    };
}

patterns! {
    DATE = r"(?ix)
        (?P<month>\b(?:\d{1,2}(?:st|nd|rd|th)?\s+)?
            (?P<name>jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)
            \.?(?:\s+\d{1,2}(?:st|nd|rd|th)?)?,?\s*(?:(?P<month_year>(?:19|20)\d\d)|['\u{2019}](?P<month_short>\d\d))\b)
      | (?P<full>\b(?P<first>\d{1,2})[/.\-](?P<second>\d{1,2})[/.\-](?P<full_year>(?:19|20)\d\d|\d\d)\b)
      | (?P<numeric>\b(?P<number>0?[1-9]|1[0-2])\s?[/.\-]\s?(?P<numeric_year>(?:19|20)\d\d)\b)
      | (?P<iso>\b(?P<iso_year>(?:19|20)\d\d)[/.\-](?P<iso_month>0[1-9]|1[0-2])\b(?:[/.\-]\d\d\b)?)
      | (?P<short>\b(?P<short_month>0[1-9]|1[0-2])/(?P<short_year>\d\d)\b)
      | (?P<school>\b(?P<school_year>(?:19|20)\d\d)[/\-\u{2013}](?P<school_end>\d\d)\b)
      | (?P<year>\b(?:19|20)\d\d\b)
      | (?P<quoted>['\u{2019}](?P<quoted_year>\d\d)\b)";
    BETWEEN = r"(?i)^\s*(?:-|\u{2013}|\u{2014}|\u{2212}|to|until|till|through)\s*$";
    TO_NOW = r"(?i)^\s*(?:(?:-|\u{2013}|\u{2014}|\u{2212}|to|until|till|through)\s*)?(?:present|now|current|currently|ongoing|today|to date|date)\b";
    SINCE = r"(?i)\bsince\s*$";
    EMAIL = r"(?i)[\p{L}0-9._%+'\-]+@[\p{L}0-9\-]+(?:\.[\p{L}0-9\-]+)*\.\p{L}{2,}";
    BROKEN_EMAIL = r"(?i)\S\s+@\s*\S|\S\s*@\s+\S|[\[(]\s*at\s*[\])]|\be-?mail\s*:\s*\S+\s+at\s+\S+";
    PHONE = r"(?:\+|\(|\b)\d[\d\s().\-\u{2010}\u{2011}]{5,}\d";
    PHONE_LABEL = r"(?i)\b(?:phone|tel|telephone|mobile|mob|cell|call|whatsapp)\b";
    BIRTH_DATE = r"(?i)^(?:date of birth|d\.?\s?o\.?\s?b\.?\b|birth\s?date|born(?:\s+on)?\b.{0,20}\d{4})|\b(?:date of birth|d\.?o\.?b\.?)\s*[:\-]?\s*\d|^age\s*[:\-]?\s*\d\d\b|[|,;]\s*age\s*[:\-]?\s*\d\d\b|\b\d\d\s+years\s+old\b";
    MARITAL = r"(?i)\bmarital\s+status\b|^(?:single|married|divorced|widowed)\s*(?:$|[,|;])|[|,;]\s*(?:married|divorced|widowed)\s*(?:$|[,|;])|\bmarried\s+with\b";
    TRAITS = r"(?i)^(?:gender|sex|religion|race|ethnicity|caste|height|weight)\s*[:\-]\s*\S|[|,;]\s*(?:gender|sex|religion|race|ethnicity|caste)\s*:\s*\S";
    ID_NUMBER = r"(?i)\b(?:social security|ssn|national insurance|ni number|passport|aadhaar|aadhar|pan (?:no|number|card)|national id|identity card|tax id)\b[^\n]{0,25}?[a-z]{0,2}\s?\d[\d \-]{4,}";
    DOUBLED = r"(?i)\b(?:the\s+the|a\s+a|an\s+an|and\s+and|of\s+of|to\s+to|in\s+in|for\s+for|with\s+with|is\s+is|at\s+at|from\s+from)\b";
}

#[cfg(test)]
#[test]
fn every_pattern_compiles() {
    for pattern in ALL {
        assert_ne!(pattern.as_str(), "");
    }
}
