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
            \.?(?:\s+\d{1,2}(?:st|nd|rd|th)?)?(?:,?\s*|[\-/])(?:(?P<month_year>(?:19|20)\d\d)|['\u{2019}](?P<month_short>\d\d))\b)
      | (?P<full>\b(?P<first>\d{1,2})[/.\-](?P<second>\d{1,2})[/.\-](?P<full_year>(?:19|20)\d\d|\d\d)\b)
      | (?P<numeric>\b(?P<number>0?[1-9]|1[0-2])\s?[/.\-]\s?(?P<numeric_year>(?:19|20)\d\d)\b)
      | (?P<iso>\b(?P<iso_year>(?:19|20)\d\d)[/.\-](?P<iso_month>0[1-9]|1[0-2])\b(?:[/.\-]\d\d\b)?)
      | (?P<short>\b(?P<short_month>0[1-9]|1[0-2])/(?P<short_year>\d\d)\b)
      | (?P<school>\b(?P<school_year>(?:19|20)\d\d)[/\-\u{2013}](?P<school_end>\d\d)\b)
      | (?P<year>\b(?:19|20)\d\d\b)
      | (?P<quoted>['\u{2019}](?P<quoted_year>\d\d)\b)";
    BETWEEN = r"(?i)^\s*(?:-|\u{2013}|\u{2014}|\u{2212}|to|until|till|through)\s*$";
    TO_NOW = r"(?i)^\s*(?:(?:-|\u{2013}|\u{2014}|\u{2212})\s*)?(?:(?:up\s+to|to|until|till?|['\u{2019}]til|through)[\s\-]+)?(?:the\s+)?(?:present|now|current|currently|ongoing|today|date|onwards?)\b";
    SINCE = r"(?i)\bsince\s*$";
    EMAIL = r"(?i)[\p{L}0-9._%+'\-]+@[\p{L}0-9\-]+(?:\.[\p{L}0-9\-]+)*\.\p{L}{2,}";
    BROKEN_EMAIL = r"(?i)(?-i:\b[\p{Ll}0-9][\p{Ll}0-9._%+'\-]*(?:\s+@\s*|\s*@\s+)[\p{Ll}0-9\-]+(?:\s?\.\s?[\p{Ll}0-9\-]+)*\s?\.\s?\p{Ll}{2,}\b)|\b[\p{L}0-9._%+'\-]+@[\p{L}0-9\-]+(?:\s\.\s?|\.\s)(?-i:com|org|net|edu|co|ac|io|de|fr|uk|ca|au)\b|[\[(]\s*at\s*[\])]|\be-?mail\s*:\s*\S+\s+at\s+\S+";
    PHONE = r"(?:\+|\(|\b)\d[\d\s()./\-\u{2010}\u{2011}]{5,}\d";
    PHONE_LABEL = r"(?i)\b(?:phone|tel|telephone|mobile|mob|cell|call|whatsapp)\b";
    BIRTH_DATE = r"(?i)^(?:date of birth|d\.?\s?o\.?\s?b\.?\b|birth\s?date|born(?:\s+(?:on|in))?\b.{0,20}\d{4})|\b(?:date of birth|d\.?o\.?b\.?)\s*[:\-]?\s*\d|(?:^|[|,;]\s*)age\s*[:\-]?\s*\d\d\s*(?:$|[|,;.]|years?\b)|\b(?:i\s+am|i['\u{2019}]m|aged)\s+\d\d\b(?:\s*(?:$|[|,;.])|[\s\-]+years?[\s\-]+old\b)|^\d\d\s+years\s+old\b";
    MARITAL = r"(?i)\bmarital\s+status\b|^(?:single|married|divorced|widowed)\s*(?:$|[|;])|[|,;]\s*(?:married|divorced|widowed)\s*(?:$|[,|;])|\bmarried\s+with\s+(?:\w+\s+)?(?:child|kid|son|daughter)";
    TRAITS = r"(?i)^(?:gender|sex|religion|race|ethnicity|caste|height|weight)\s*[:\-]\s*\S|[|,;]\s*(?:gender|sex|religion|race|ethnicity|caste)\s*:\s*\S";
    ID_NUMBER = r"(?i)\b(?:social security|ssn|national insurance|ni\s+(?:number|no|num|nr)|nino|passport|aadhaar|aadhar|pan|national id|national identity|identity card|id card|tax id|tin)(?:\s+(?:card|number|no|num|nr|id))*\.?\s*(?:[:#.\-]|is\b)?\s*(?P<number>[a-z]{0,5}\s?\d[a-z\d \-]{3,}[a-z\d])";
    NI_NUMBER = r"(?i)\bni[\s:#.\-]*[a-z]{2}\s?\d\d\s?\d\d\s?\d\d\s?[a-d]\b";
    DOUBLED = r"(?i)\b(?:(the)\s+(the)|(a)\s+(a)|(an)\s+(an)|(and)\s+(and)|(of)\s+(of)|(to)\s+(to)|(in)\s+(in)|(for)\s+(for)|(with)\s+(with)|(is)\s+(is)|(at)\s+(at)|(from)\s+(from))\b";
    SHORT_RANGE = r"(?ix)
        \b(?P<from>jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\.?[\s\-/]?(?P<from_year>\d\d)
        \s*(?:-|\u{2013}|\u{2014}|\u{2212}|to|until|till|through)\s*
        (?:(?P<to>jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\.?[\s\-/]?(?P<to_year>\d\d)\b
          |(?:(?:up\s+to|to|until|till?)\s+)?(?:present|now|current|ongoing|today|date)\b)";
    DURATION = r"(?i)\b(?P<count>\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty)(?:\.\d)?\s*\+?\s*(?:-\s*)?(?P<unit>years?|yrs?|months?|mos?)\b";
    PART_END = r"\b(?:required|needed|necessary|essential|preferred|desirable|but)\b|[;:]|\s[-\x{2013}\x{2014}]\s";
    NOT_NEEDED = r"\b(?:(?:is|are|will)\s*)?(?:not|n['\x{2019}]t)(?: be)? (?:required|needed|necessary)$";
    NO_NEED = r"\b(?:do|will|wo)\s*(?:not|n['\x{2019}]t) (?:need|have to)\b(?: to)?(?: have\b| hold\b)?";
    NO = r"\bno\b";
    NEEDED = r"(?: (?:is|are))? (?:required|needed|necessary)$";
    GIVEN = r"\b(?:train you (?:in|on)|pay for your)\b";
    LOWER_I = r"(?:^|[\s(])(i (?:am|was|have|had|can|could|will|would|did|do|also|work|worked|want|wanted|love|loved|like|liked|enjoy|enjoyed|managed|led|helped|learned|learnt|made|ran|took|trained|speak)|i['\u{2019}](?:m|ve|ll|d))\b";
}

/// Phrases that are never right, and what to write instead.
pub(super) static PHRASES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    PHRASE_LIST
        .iter()
        .map(|(pattern, right)| (compile(pattern), *right))
        .collect()
});

const PHRASE_LIST: &[(&str, &str)] = &[
    (r"(?i)\b(could|should|would) of\b", "$1 have"),
    (
        r"(?i)\b(more|less|better|rather|fewer|greater|higher|faster|larger|other) then (\d+|a|an|the|expected|average|one|two|three)\b",
        "$1 than $2",
    ),
    (r"(?i)\b(more) then\b$", "$1 than"),
    (
        r"(?i)\b(account|area|assistant|bank|bar|branch|case|department|deputy|duty|event|events|finance|floor|general|hotel|kitchen|line|marketing|nurse|office|operations|product|production|project|regional|restaurant|sales|senior|shift|shop|site|store|team|ward|warehouse) (m|M)anger(s?)\b",
        "$1 ${2}anager$3",
    ),
    (
        r"(?i)\b(c)ostumer (service|services|care|support|satisfaction|relations|experience|needs|base|complaints|enquiries|queries)\b",
        "${1}ustomer $2",
    ),
    (
        r"(?i)\b(p)ubic (health|relations|sector|service|services|speaking|transport|school|library|events|safety)\b",
        "${1}ublic $2",
    ),
    (r"(?i)\bto asses\b", "to assess"),
    (r"(?i)\b(r)esponsible of\b", "${1}esponsible for"),
    (r"(?i)\b(t)here own\b", "${1}heir own"),
    (r"(?i)\b(i)t['\u{2019}]s own\b", "${1}ts own"),
    (r"(?i)\b(have|has|had) went\b", "$1 gone"),
    (r"(?i)\b(have|has|had) wrote\b", "$1 written"),
    (r"(?i)\b(have|has|had) took\b", "$1 taken"),
    (r"(?i)\b(have|has|had) gave\b", "$1 given"),
    (r"(?i)\b(have|has|had) began\b", "$1 begun"),
    (r"(?i)\b(have|has|had) chose\b", "$1 chosen"),
    (r"(?i)\b(have|has|had) drove\b", "$1 driven"),
    (r"(?i)\b(have|has|had) spoke\b", "$1 spoken"),
    (r"(?i)\b(have|has|had) grew\b", "$1 grown"),
    (
        r"(?i)\b(graduated|ranging|ranged|benefited|originally) form\b",
        "$1 from",
    ),
];

#[cfg(test)]
#[test]
fn every_pattern_compiles() {
    assert_eq!(PHRASES.len(), PHRASE_LIST.len());
    for pattern in ALL {
        assert_ne!(pattern.as_str(), "");
    }
}
