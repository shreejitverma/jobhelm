//! Dates and date ranges, as people write them in a CV.

use super::patterns::{BETWEEN, DATE, DURATION, SINCE, TO_NOW};
use regex::Captures;

/// How a date is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    /// "March 2021" or "Mar 2021".
    Named,
    /// "03/2021" or "2021-03".
    Numeric,
    /// "2021".
    Year,
    /// "03/04/2021", which is March in one country and April in another.
    Unclear,
    /// "Jan '21" or "01/21".
    ShortYear,
}

/// One date. Months are counted from year 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Date {
    pub style: Style,
    pub first_month: i32,
    pub last_month: i32,
    pub start: usize,
    pub end: usize,
}

/// A start and an end, in months from year 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DateRange {
    pub start: i32,
    pub end: i32,
    pub styles: (Style, Option<Style>),
    /// True when both ends are written to the month, so that their order can be judged.
    pub to_the_month: bool,
}

/// Every date in a line, in order.
pub(super) fn find(line: &str) -> Vec<Date> {
    DATE.captures_iter(line)
        .filter_map(|found| date(&found))
        .collect()
}

fn date(found: &Captures<'_>) -> Option<Date> {
    let whole = found.get(0)?;
    let number = |name: &str| {
        found
            .name(name)
            .and_then(|value| value.as_str().parse::<i32>().ok())
    };
    let full_year = |short: i32| {
        if short < 70 {
            2000 + short
        } else {
            1900 + short
        }
    };
    let (style, year, month) = if let Some(name) = found.name("name") {
        let month = month_number(name.as_str())?;
        match (number("month_year"), number("month_short")) {
            (Some(year), _) => (Style::Named, year, Some(month)),
            (None, Some(year)) => (Style::ShortYear, full_year(year), Some(month)),
            (None, None) => return None,
        }
    } else if let (Some(first), Some(second)) = (number("first"), number("second")) {
        let year = number("full_year")?;
        let short = year < 100;
        let year = if short { full_year(year) } else { year };
        let plausible =
            (1..=31).contains(&first) && (1..=31).contains(&second) && first.min(second) <= 12;
        if !plausible {
            return None;
        }
        let unclear = first <= 12 && second <= 12 && first != second;
        let month = if first > 12 { second } else { first };
        let style = match (unclear, short) {
            (true, _) => Style::Unclear,
            (false, true) => Style::ShortYear,
            (false, false) => Style::Numeric,
        };
        (style, year, Some(month))
    } else if let Some(year) = number("numeric_year") {
        (Style::Numeric, year, number("number"))
    } else if let Some(year) = number("iso_year") {
        (Style::Numeric, year, number("iso_month"))
    } else if let Some(year) = number("short_year") {
        (Style::ShortYear, full_year(year), number("short_month"))
    } else if let Some(year) = number("school_year") {
        // "2019-20" and "2019/20" are school years.
        let end = number("school_end")?;
        let last = year - year % 100 + end;
        return (last >= year && last - year < 60).then_some(Date {
            style: Style::Year,
            first_month: year * 12,
            last_month: last * 12 + 11,
            start: whole.start(),
            end: whole.end(),
        });
    } else if let Some(year) = number("quoted_year") {
        (Style::ShortYear, full_year(year), None)
    } else {
        (Style::Year, number("year")?, None)
    };
    Some(Date {
        style,
        first_month: year * 12 + month.map_or(0, |month| month - 1),
        last_month: year * 12 + month.map_or(11, |month| month - 1),
        start: whole.start(),
        end: whole.end(),
    })
}

fn month_number(name: &str) -> Option<i32> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let start = name.get(..3)?.to_ascii_lowercase();
    let index = MONTHS.iter().position(|month| *month == start)?;
    i32::try_from(index + 1).ok()
}

/// Every range in a line: "2019 - 2021", "Mar 2020 to present", "since 2018", "2019/20".
/// "Present" is the end of `this_year`.
pub(super) fn ranges(line: &str, this_year: i32) -> Vec<DateRange> {
    let dates = find(line);
    let mut out = Vec::new();
    let mut index = 0;
    while let Some(first) = dates.get(index) {
        index += 1;
        let after = &line[first.end..];
        if let Some(second) = dates.get(index)
            && BETWEEN.is_match(&line[first.end..second.start])
        {
            index += 1;
            out.push(DateRange {
                start: first.first_month,
                end: second.last_month,
                styles: (first.style, Some(second.style)),
                to_the_month: first.style != Style::Year && second.style != Style::Year,
            });
        } else if TO_NOW.is_match(after) || SINCE.is_match(&line[..first.start]) {
            out.push(DateRange {
                start: first.first_month,
                end: (this_year * 12 + 11).max(first.first_month),
                styles: (first.style, None),
                to_the_month: false,
            });
        } else if first.last_month - first.first_month > 11 {
            out.push(DateRange {
                start: first.first_month,
                end: first.last_month,
                styles: (first.style, None),
                to_the_month: false,
            });
        }
    }
    out
}

/// How long a line says something lasted, in months: "Cook (2 years 6 months)".
pub(super) fn duration(line: &str) -> Option<i32> {
    const NUMBERS: [&str; 12] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ];
    let months: i32 = DURATION
        .captures_iter(line)
        // "9 years old" and "Year 5" are about pupils.
        .filter(|found| {
            let after = found.get(0).map_or("", |whole| &line[whole.end()..]);
            !after.trim_start().starts_with("old")
        })
        .filter_map(|found| {
            let count = found["count"].to_lowercase();
            let count = match NUMBERS.iter().position(|number| *number == count) {
                Some(index) => i32::try_from(index + 1).ok()?,
                None if count == "fifteen" => 15,
                None if count == "twenty" => 20,
                None => count.parse().ok()?,
            };
            let is_year = found["unit"].to_lowercase().starts_with('y');
            Some(if is_year { count * 12 } else { count })
        })
        .sum();
    (months > 0).then_some(months)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles(line: &str) -> Vec<Style> {
        find(line).iter().map(|date| date.style).collect()
    }

    #[test]
    fn reads_the_ways_people_write_dates() {
        for (text, style, month) in [
            ("March 2021", Style::Named, 2021 * 12 + 2),
            ("Sept. 2020", Style::Named, 2020 * 12 + 8),
            ("12 May 2019", Style::Named, 2019 * 12 + 4),
            ("May 12, 2019", Style::Named, 2019 * 12 + 4),
            ("03/2021", Style::Numeric, 2021 * 12 + 2),
            ("3.2021", Style::Numeric, 2021 * 12 + 2),
            ("2021-03", Style::Numeric, 2021 * 12 + 2),
            ("2021-03-15", Style::Numeric, 2021 * 12 + 2),
            ("25/12/2020", Style::Numeric, 2020 * 12 + 11),
            ("03/04/2021", Style::Unclear, 2021 * 12 + 2),
            ("Jan '19", Style::ShortYear, 2019 * 12),
            ("01/19", Style::ShortYear, 2019 * 12),
            ("'98", Style::ShortYear, 1998 * 12),
            ("2018", Style::Year, 2018 * 12),
        ] {
            let dates = find(text);
            assert_eq!(dates.len(), 1, "{text}: {dates:?}");
            assert_eq!(
                (dates[0].style, dates[0].first_month),
                (style, month),
                "{text}"
            );
        }
    }

    #[test]
    fn numbers_that_are_not_dates_are_left_alone() {
        for text in [
            "07700 900142",
            "$340,000",
            "28-bed unit",
            "24/7 cover",
            "BS 7671",
            "2,300 records",
            "1/2 day",
        ] {
            assert_eq!(styles(text), [], "{text}");
        }
    }

    #[test]
    fn reads_ranges() {
        let one = |text: &str| {
            let found = ranges(text, 2031);
            assert_eq!(found.len(), 1, "{text}: {found:?}");
            found[0]
        };
        let range = one("Nurse, March 2019 \u{2013} Feb 2021");
        assert_eq!((range.start, range.end), (2019 * 12 + 2, 2021 * 12 + 1));
        assert!(range.to_the_month);
        let range = one("2015-2018");
        assert_eq!((range.start, range.end), (2015 * 12, 2018 * 12 + 11));
        let range = one("2018-20");
        assert_eq!((range.start, range.end), (2018 * 12, 2020 * 12 + 11));
        for text in [
            "06/2017 - Present",
            "since 2017",
            "2017 to date",
            "Jan 2017-now",
        ] {
            assert_eq!(one(text).end, 2031 * 12 + 11, "{text}");
        }
        let started_later = ranges("2033 to present", 2031)[0];
        assert!(started_later.end >= started_later.start);
        assert_eq!(ranges("Graduated 2018, started 2019", 2031), []);
    }

    #[test]
    fn reads_durations() {
        for (text, months) in [
            ("Cook, Blue Door Cafe (3 years)", Some(36)),
            ("Nurse - 2 yrs 6 mos", Some(30)),
            ("Driver, 18 months", Some(18)),
            ("Teacher, five years", Some(60)),
            ("Farmer, fifteen years", Some(180)),
            ("Sailor, twenty years", Some(240)),
            ("Mechanic, 10+ years", Some(120)),
            ("Babysat two boys, 9 years old", None),
            ("Year 5 teacher", None),
            ("Cook, 2019 - 2021", None),
        ] {
            assert_eq!(duration(text), months, "{text}");
        }
    }
}
