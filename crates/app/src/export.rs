//! Applications as a spreadsheet.

use jobhelm_core::{Application, FoundThrough, Stage};

/// The names of the columns, in order.
pub(crate) const HEADER: [&str; 14] = [
    "Company",
    "Role",
    "Stage",
    "Applied on",
    "Next action",
    "Next action on",
    "Link",
    "Notes",
    "Found through",
    "Worked there before",
    "CV",
    "Added",
    "Changed",
    "Id",
];

/// The applications as CSV.
pub(crate) fn csv(applications: &[Application]) -> Result<Vec<u8>, csv::Error> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record(HEADER)?;
    for application in applications {
        let draft = &application.draft;
        let day = |day: Option<jiff::civil::Date>| day.map(|day| day.to_string());
        let row = [
            draft.company.clone(),
            draft.role.clone(),
            stage_name(draft.stage).to_owned(),
            day(draft.applied_on).unwrap_or_default(),
            draft.next_action.clone(),
            day(draft.next_action_on).unwrap_or_default(),
            draft.url.clone(),
            draft.notes.clone(),
            draft
                .found_through
                .map_or("", found_through_name)
                .to_owned(),
            if draft.worked_there_before { "Yes" } else { "" }.to_owned(),
            application.cv_name.clone().unwrap_or_default(),
            application.created_at.to_string(),
            application.updated_at.to_string(),
            application.id.to_string(),
        ];
        writer.write_record(row.each_ref().map(|cell| harmless(cell)))?;
    }
    writer
        .into_inner()
        .map_err(|error| error.into_error().into())
}

/// Spreadsheets run a cell that starts like a formula. A quote in front makes
/// it text. In some countries they also split a cell at a semicolon, so the
/// same counts for each part of it.
fn harmless(cell: &str) -> String {
    map_parts(cell, |part| {
        if is_formula(part.trim_start_matches('\'')) {
            format!("'{part}")
        } else {
            part.to_owned()
        }
    })
}

/// The text that [`harmless`] was given.
pub(crate) fn as_written(cell: &str) -> String {
    map_parts(cell, |part| match part.strip_prefix('\'') {
        Some(rest) if is_formula(rest.trim_start_matches('\'')) => rest.to_owned(),
        _ => part.to_owned(),
    })
}

fn is_formula(text: &str) -> bool {
    text.starts_with([
        '=', '+', '-', '@', '\u{ff1d}', '\u{ff0b}', '\u{ff0d}', '\u{ff20}',
    ])
}

/// Changes each part of a cell that a spreadsheet could take for a cell.
fn map_parts(cell: &str, change: impl Fn(&str) -> String) -> String {
    cell.split_inclusive([';', ',', '\t', '|', '\n', '\r'])
        .map(change)
        .collect()
}

/// A way of finding a job as people say it.
pub(crate) const fn found_through_name(way: FoundThrough) -> &'static str {
    match way {
        FoundThrough::EmployerSite => "Employer site",
        FoundThrough::JobBoard => "Job board",
        FoundThrough::Referral => "Referral",
        FoundThrough::Recruiter => "Recruiter",
        FoundThrough::Event => "Event",
        FoundThrough::Other => "Other",
    }
}

/// A stage as people say it.
pub(crate) const fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Saved => "Saved",
        Stage::Applied => "Applied",
        Stage::Assessment => "Assessment",
        Stage::Interview => "Interview",
        Stage::Offer => "Offer",
        Stage::Accepted => "Accepted",
        Stage::Rejected => "Rejected",
        Stage::Withdrawn => "Withdrawn",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_part_of_a_cell_can_run_and_the_text_comes_back() {
        for (text, safe) in [
            ("=1+1", "'=1+1"),
            ("a;=7", "a;'=7"),
            ("a;'=7", "a;''=7"),
            ("'=1", "''=1"),
            ("a\t@b,-c\n+d", "a\t'@b,'-c\n'+d"),
            ("It's fine; really - yes", "It's fine; really - yes"),
            ("", ""),
        ] {
            assert_eq!(harmless(text), safe);
            assert_eq!(as_written(safe), text);
        }
    }
}
