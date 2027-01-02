//! The store, through its public interface.

#![allow(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure report"
)]

use jiff::{SignedDuration, Timestamp, ToSpan, ZonedDateTime, civil::Date, tz::TimeZone};
use jobhelm_core::{
    Application, ApplicationDraft, ApplicationUpdate, BoardOutcome, Decision, Duplicate,
    FoundThrough, ImportDone, Imported, JobQuery, Level, Locations, PersonDraft, Posting, Reply,
    Signal, SourceVerdict, Stage, StageChange, Store, StoreError, Workplace,
};

const BOARD: &str = "greenhouse:acme";

fn today() -> Date {
    ZonedDateTime::now().date()
}

/// Noon, where the test runs, some days ago.
fn days_ago(days: i32) -> Timestamp {
    today()
        .checked_sub(days.days())
        .unwrap()
        .at(12, 0, 0, 0)
        .to_zoned_datetime(TimeZone::system())
        .unwrap()
        .timestamp()
}

fn day(days_ago: i32) -> Date {
    today().checked_sub(days_ago.days()).unwrap()
}

fn posting(external_id: &str, title: &str) -> Posting {
    Posting {
        source: BOARD.into(),
        external_id: external_id.into(),
        company: "Acme".into(),
        title: title.into(),
        url: format!("https://jobs.example/{external_id}"),
        location: "Leeds".into(),
        workplace: None,
        level: None,
        posted_on: None,
        description: String::new(),
        pay: None,
    }
}

fn draft(company: &str, role: &str, stage: Stage) -> ApplicationDraft {
    ApplicationDraft {
        job_id: None,
        company: company.into(),
        role: role.into(),
        url: String::new(),
        stage,
        applied_on: None,
        next_action: String::new(),
        next_action_on: None,
        notes: String::new(),
        found_through: None,
        worked_there_before: false,
        cv_id: None,
    }
}

/// Saves a change made from the application as it is now.
fn change(
    store: &mut Store,
    id: i64,
    draft: &ApplicationDraft,
    now: Timestamp,
) -> Result<Application, StoreError> {
    let all = store.applications()?;
    let update = ApplicationUpdate {
        draft: draft.clone(),
        updated_at: all
            .iter()
            .find(|each| each.id == id)
            .map_or(now, |each| each.updated_at),
        undoes: None,
    };
    store.update_application(id, &update, now)
}

fn reply(id: &str, from_name: &str, from_address: &str, subject: &str, signal: Signal) -> Reply {
    Reply {
        message_id: id.into(),
        account: "sam@mail.example".into(),
        from_name: from_name.into(),
        from_address: from_address.into(),
        subject: subject.into(),
        snippet: "Hello Sam".into(),
        received_at: days_ago(3),
        signal,
    }
}

fn titles(store: &Store, query: &JobQuery) -> Vec<String> {
    let page = store.jobs(query).unwrap();
    page.items
        .into_iter()
        .map(|job| job.posting.title)
        .collect()
}

fn search(text: &str) -> JobQuery {
    JobQuery {
        text: text.into(),
        ..JobQuery::default()
    }
}

/// What a message is taken to be about, with these applications in the store.
fn suggested(
    applications: &[(&str, &str, Stage)],
    message: Reply,
) -> (Option<String>, Option<Stage>) {
    let mut store = Store::in_memory().unwrap();
    for (company, role, stage) in applications {
        store
            .add_application(&draft(company, role, *stage), days_ago(5))
            .unwrap();
    }
    store.queue_replies(&[message], days_ago(1)).unwrap();
    let suggestion = store.suggestions().unwrap().remove(0);
    let about = suggestion.application_id.map(|id| {
        let applications = store.applications().unwrap();
        let application = applications.into_iter().find(|a| a.id == id).unwrap();
        format!("{}: {}", application.draft.company, application.draft.role)
    });
    (about, suggestion.proposed_stage)
}

// Postings

#[test]
fn a_board_read_adds_updates_closes_and_reopens() {
    let mut store = Store::in_memory().unwrap();
    let (nurse, cook) = (posting("1", "Nurse"), posting("2", "Cook"));
    let outcome = |added, updated, closed| BoardOutcome {
        added,
        updated,
        closed,
    };

    let both = [nurse.clone(), cook.clone()];
    assert_eq!(
        store.record_board(BOARD, &both, true, days_ago(4)).unwrap(),
        outcome(2, 0, 0)
    );
    assert_eq!(
        store.record_board(BOARD, &both, true, days_ago(3)).unwrap(),
        outcome(0, 0, 0)
    );

    let renamed = posting("1", "Senior Nurse");
    assert_eq!(
        store
            .record_board(BOARD, &[renamed], true, days_ago(2))
            .unwrap(),
        outcome(0, 1, 1)
    );
    assert_eq!(titles(&store, &JobQuery::default()), ["Senior Nurse"]);
    let closed = store.job_by_url(&cook.url).unwrap().unwrap();
    assert_eq!(closed.closed_at, Some(days_ago(2)));

    assert_eq!(
        store.record_board(BOARD, &both, true, days_ago(1)).unwrap(),
        outcome(0, 2, 0)
    );
    let reopened = store.job_by_url(&cook.url).unwrap().unwrap();
    assert_eq!(reopened.closed_at, None);
    assert_eq!(reopened.id, closed.id);
    assert_eq!(reopened.first_seen, days_ago(4));
}

#[test]
fn a_partial_read_closes_nothing() {
    let mut store = Store::in_memory().unwrap();
    let both = [posting("1", "Nurse"), posting("2", "Cook")];
    store.record_board(BOARD, &both, true, days_ago(2)).unwrap();

    let outcome = store.record_board(BOARD, &[], false, days_ago(1)).unwrap();

    assert_eq!(outcome, BoardOutcome::default());
    assert_eq!(store.jobs(&JobQuery::default()).unwrap().total, 2);
    assert_eq!(store.open_jobs().unwrap()[BOARD], 2);
}

#[test]
fn reading_one_board_leaves_the_others_alone() {
    let mut store = Store::in_memory().unwrap();
    let other = Posting {
        source: "lever:globex".into(),
        ..posting("1", "Baker")
    };
    store
        .record_board("lever:globex", &[other], true, days_ago(2))
        .unwrap();
    store
        .record_board(BOARD, &[posting("1", "Nurse")], true, days_ago(2))
        .unwrap();
    store.record_board(BOARD, &[], true, days_ago(1)).unwrap();
    assert_eq!(titles(&store, &JobQuery::default()), ["Baker"]);
}

#[test]
fn a_posting_from_another_board_is_refused_and_nothing_is_saved() {
    let mut store = Store::in_memory().unwrap();
    let stray = Posting {
        source: "lever:globex".into(),
        ..posting("2", "Cook")
    };
    let error = store
        .record_board(BOARD, &[posting("1", "Nurse"), stray], true, days_ago(1))
        .unwrap_err();
    assert!(matches!(error, StoreError::Invalid(_)));
    assert_eq!(store.jobs(&JobQuery::default()).unwrap().total, 0);
}

#[test]
fn a_posting_listed_twice_is_stored_once() {
    let mut store = Store::in_memory().unwrap();
    let twice = [posting("1", "Nurse"), posting("1", "Nurse")];
    let outcome = store
        .record_board(BOARD, &twice, true, days_ago(1))
        .unwrap();
    assert_eq!((outcome.added, outcome.updated), (1, 0));
}

#[test]
fn a_posting_is_stored_as_published() {
    let mut store = Store::in_memory().unwrap();
    let full = Posting {
        workplace: Some(Workplace::OnSite),
        level: Some(Level::Entry),
        posted_on: Some(day(3)),
        description: "Care for patients.\nNights.".into(),
        pay: Some("GBP 30,000 to 35,000 a year".into()),
        ..posting("1", "Nurse")
    };
    store
        .record_board(BOARD, std::slice::from_ref(&full), true, days_ago(1))
        .unwrap();
    let listed = store.jobs(&JobQuery::default()).unwrap().items.remove(0);
    assert_eq!(listed.posting, full);
    assert_eq!(store.job(listed.id).unwrap(), Some(listed));
    assert_eq!(store.job(99).unwrap(), None);

    // New pay replaces the old, and pay that is no longer published goes away.
    for pay in [Some("GBP 31,000 a year".to_owned()), None] {
        let changed = Posting {
            pay,
            ..full.clone()
        };
        let outcome = store
            .record_board(BOARD, std::slice::from_ref(&changed), true, days_ago(0))
            .unwrap();
        assert_eq!(outcome.updated, 1);
        assert_eq!(
            store.jobs(&JobQuery::default()).unwrap().items[0].posting,
            changed
        );
    }
}

#[test]
fn feed_postings_close_when_no_read_lists_them_for_a_while() {
    let mut store = Store::in_memory().unwrap();
    let feed = |id: &str| Posting {
        source: "remotive".into(),
        ..posting(id, id)
    };
    store
        .record_board(
            "remotive",
            &[feed("stays"), feed("gone")],
            false,
            days_ago(40),
        )
        .unwrap();
    store
        .record_board(BOARD, &[posting("other", "other")], true, days_ago(40))
        .unwrap();
    store
        .record_board("remotive", &[feed("stays")], false, days_ago(20))
        .unwrap();
    let mut close = |days| {
        let now = days_ago(0);
        store
            .close_unlisted("remotive", days_ago(days), now)
            .unwrap()
    };
    assert_eq!(close(41), 0);
    assert_eq!(close(30), 1);
    assert_eq!(close(30), 0);
    assert_eq!(titles(&store, &JobQuery::default()), ["other", "stays"]);

    // Listed again, it is open again.
    let outcome = store
        .record_board("remotive", &[feed("gone")], false, days_ago(0))
        .unwrap();
    assert_eq!(outcome.updated, 1);
    assert_eq!(store.jobs(&JobQuery::default()).unwrap().total, 3);
}

#[test]
fn closing_a_board_can_be_undone_exactly() {
    let mut store = Store::in_memory().unwrap();
    let both = [posting("1", "Nurse"), posting("2", "Cook")];
    store.record_board(BOARD, &both, true, days_ago(5)).unwrap();
    store
        .record_board(BOARD, &both[..1], true, days_ago(4))
        .unwrap();
    store.close_board(BOARD, days_ago(3)).unwrap();
    assert_eq!(titles(&store, &JobQuery::default()), [""; 0]);
    store.reopen_board(BOARD, days_ago(3)).unwrap();
    assert_eq!(titles(&store, &JobQuery::default()), ["Nurse"]);
}

#[test]
fn a_description_fetched_later_is_kept_and_can_be_searched() {
    let mut store = Store::in_memory().unwrap();
    let listed = Posting {
        description: String::new(),
        ..posting("1", "Nurse")
    };
    let read = [listed];
    store.record_board(BOARD, &read, true, days_ago(2)).unwrap();
    let id = store.jobs(&JobQuery::default()).unwrap().items[0].id;
    let job = store
        .set_description(id, "Care on a Night ward", days_ago(2))
        .unwrap();
    assert_eq!(job.posting.description, "Care on a Night ward");
    let outcome = store.record_board(BOARD, &read, true, days_ago(1)).unwrap();
    assert_eq!(outcome, BoardOutcome::default());
    assert_eq!(titles(&store, &search("night")), ["Nurse"]);
    assert!(matches!(
        store.set_description(99, "x", days_ago(0)),
        Err(StoreError::NotFound("job"))
    ));
}

#[test]
fn text_search_needs_every_word_and_ignores_case_in_any_language() {
    let mut store = Store::in_memory().unwrap();
    let mut postings = [
        posting("1", "ÉCOLE Teacher"),
        posting("2", "C++ Developer"),
        posting("3", "100% Remote Cook"),
    ];
    postings[0].location = "Zürich".into();
    postings[1].description = "Build tools with a friendly team".into();
    store
        .record_board(BOARD, &postings, true, days_ago(1))
        .unwrap();
    for (text, expected) in [
        ("école ZÜRICH", vec!["ÉCOLE Teacher"]),
        ("c++", vec!["C++ Developer"]),
        ("friendly acme", vec!["C++ Developer"]),
        ("100%", vec!["100% Remote Cook"]),
        ("teacher cook", vec![]),
        ("%", vec!["100% Remote Cook"]),
        ("'; DROP TABLE jobs; --", vec![]),
    ] {
        assert_eq!(titles(&store, &search(text)), expected, "{text}");
    }
    assert_eq!(store.jobs(&search("  ")).unwrap().total, 3);
}

#[test]
fn filters_combine_and_pages_follow_on() {
    let mut store = Store::in_memory().unwrap();
    let make = |id: &str, level, workplace, days: Option<i32>| Posting {
        level,
        workplace,
        posted_on: days.map(day),
        ..posting(id, id)
    };
    let postings = [
        make("new", Some(Level::Entry), Some(Workplace::Remote), Some(0)),
        make(
            "week",
            Some(Level::Senior),
            Some(Workplace::Remote),
            Some(7),
        ),
        make("old", Some(Level::Entry), Some(Workplace::OnSite), Some(40)),
        make("undated", None, None, None),
    ];
    // First seen 20 days ago, which is what counts for the one without a date.
    store
        .record_board(BOARD, &postings, true, days_ago(20))
        .unwrap();

    let all = JobQuery::default();
    assert_eq!(titles(&store, &all), ["new", "week", "undated", "old"]);
    let recent = |days| JobQuery {
        posted_within_days: Some(days),
        ..JobQuery::default()
    };
    assert_eq!(titles(&store, &recent(7)), ["new", "week"]);
    assert_eq!(titles(&store, &recent(6)), ["new"]);
    assert_eq!(titles(&store, &recent(20)), ["new", "week", "undated"]);
    assert_eq!(titles(&store, &recent(u32::MAX)).len(), 4);

    let entry_or_senior_remote = JobQuery {
        levels: vec![Level::Entry, Level::Senior],
        workplaces: vec![Workplace::Remote],
        ..JobQuery::default()
    };
    assert_eq!(titles(&store, &entry_or_senior_remote), ["new", "week"]);

    let second_page = JobQuery {
        limit: 2,
        offset: 2,
        ..JobQuery::default()
    };
    let page = store.jobs(&second_page).unwrap();
    assert_eq!((page.items.len(), page.total), (2, 4));
    assert_eq!(page.items[0].posting.title, "undated");
}

#[test]
fn hidden_and_closed_postings_show_only_when_asked_for() {
    let mut store = Store::in_memory().unwrap();
    let both = [posting("1", "Nurse"), posting("2", "Cook")];
    store.record_board(BOARD, &both, true, days_ago(3)).unwrap();
    store
        .record_board(BOARD, &both[..1], true, days_ago(2))
        .unwrap();
    let nurse = store.job_by_url(&both[0].url).unwrap().unwrap().id;
    store.set_hidden(nurse, true).unwrap();

    assert_eq!(store.jobs(&JobQuery::default()).unwrap().total, 0);
    let hidden = JobQuery {
        include_hidden: true,
        ..JobQuery::default()
    };
    assert_eq!(titles(&store, &hidden), ["Nurse"]);
    let closed = JobQuery {
        include_closed: true,
        ..JobQuery::default()
    };
    assert_eq!(titles(&store, &closed), ["Cook"]);

    // Reading the board again does not bring a hidden posting back.
    store
        .record_board(BOARD, &[posting("1", "Nurse II")], true, days_ago(1))
        .unwrap();
    assert!(store.job(nurse).unwrap().unwrap().hidden);
    store.set_hidden(nurse, false).unwrap();
    assert_eq!(titles(&store, &JobQuery::default()), ["Nurse II"]);
    assert!(matches!(
        store.set_hidden(99, true),
        Err(StoreError::NotFound(_))
    ));
}

// Applications

#[test]
fn every_stage_change_is_in_the_history() {
    let mut store = Store::in_memory().unwrap();
    let mut edited = draft(" Acme ", "Nurse", Stage::Saved);
    let added = store.add_application(&edited, days_ago(3)).unwrap();
    assert_eq!(added.draft.company, "Acme");
    assert_eq!(added.created_at, days_ago(3));

    edited.notes = "Ask about shifts".into();
    change(&mut store, added.id, &edited, days_ago(2)).unwrap();
    edited.stage = Stage::Applied;
    let updated = change(&mut store, added.id, &edited, days_ago(1)).unwrap();
    assert_eq!(updated.updated_at, days_ago(1));
    assert_eq!(updated.created_at, days_ago(3));

    let unchanged = change(&mut store, added.id, &edited, days_ago(0)).unwrap();
    assert_eq!(unchanged, updated);
    assert_eq!(store.applications().unwrap(), [updated]);
    assert_eq!(
        store.history(added.id).unwrap(),
        [
            StageChange {
                from: None,
                to: Stage::Saved,
                at: days_ago(3),
                by_email: false
            },
            StageChange {
                from: Some(Stage::Saved),
                to: Stage::Applied,
                at: days_ago(1),
                by_email: false
            },
        ]
    );
}

#[test]
fn a_change_made_from_an_old_version_is_refused_and_loses_nothing() {
    let mut store = Store::in_memory().unwrap();
    let old = store
        .add_application(&draft("Acme", "Nurse", Stage::Applied), days_ago(3))
        .unwrap();
    let mut noted = old.draft.clone();
    noted.notes = "Ask about shifts".into();
    let newer = change(&mut store, old.id, &noted, days_ago(2)).unwrap();

    let mut moved = ApplicationUpdate {
        draft: old.draft.clone(),
        updated_at: old.updated_at,
        undoes: None,
    };
    moved.draft.stage = Stage::Interview;
    let refused = store.update_application(old.id, &moved, days_ago(1));
    assert!(matches!(refused, Err(StoreError::Conflict(_))));
    assert_eq!(store.applications().unwrap(), std::slice::from_ref(&newer));
    assert_eq!(store.history(old.id).unwrap().len(), 1);

    // An approved email counts as a change too.
    let message = reply("<1@x>", "Acme", "hr@acme.example", "Hi", Signal::Interview);
    store.queue_replies(&[message], days_ago(1)).unwrap();
    let suggestion = store.suggestions().unwrap()[0].id;
    let approve = Decision::Approve {
        application_id: old.id,
        stage: Stage::Interview,
    };
    store.decide(suggestion, approve, days_ago(1)).unwrap();
    let stale = ApplicationUpdate {
        draft: old.draft,
        updated_at: newer.updated_at,
        undoes: None,
    };
    let refused = store.update_application(old.id, &stale, days_ago(0));
    assert!(matches!(refused, Err(StoreError::Conflict(_))));
    assert_eq!(
        store.applications().unwrap()[0].draft.stage,
        Stage::Interview
    );
}

#[test]
fn deleting_an_old_version_is_refused_and_loses_nothing() {
    let mut store = Store::in_memory().unwrap();
    let added = store
        .add_application(&draft("Acme", "Nurse", Stage::Saved), days_ago(2))
        .unwrap();
    let mut noted = added.draft.clone();
    noted.notes = "Ask about shifts".into();
    let newer = change(&mut store, added.id, &noted, days_ago(1)).unwrap();

    let refused = store.delete_application(added.id, added.updated_at);
    assert!(matches!(refused, Err(StoreError::Conflict(_))));
    assert_eq!(store.applications().unwrap(), std::slice::from_ref(&newer));
    assert_eq!(store.history(added.id).unwrap().len(), 1);

    store
        .delete_application(added.id, newer.updated_at)
        .unwrap();
    assert_eq!(store.applications().unwrap(), vec![]);
}

#[test]
fn a_link_with_extra_parts_finds_its_job_and_never_another() {
    let mut store = Store::in_memory().unwrap();
    let at = |id: &str, url: &str| Posting {
        url: url.into(),
        ..posting(id, "Nurse")
    };
    let all = [
        at("1", "https://jobs.example/1"),
        at("2", "https://careers.example/jobs?id=2"),
        at("3", "https://twins.example/job/"),
        at("4", "https://twins.example/job"),
    ];
    store.record_board(BOARD, &all, true, days_ago(1)).unwrap();
    let found = |link: &str| {
        let job = store.job_by_url(link).unwrap();
        job.map(|job| job.posting.external_id)
    };
    for (link, expected) in [
        ("https://jobs.example/1", Some("1")),
        (
            "https://jobs.example/1/?utm_source=a-friend#apply",
            Some("1"),
        ),
        ("https://careers.example/jobs?utm_source=x&id=2", Some("2")),
        ("https://twins.example/job", Some("4")),
        // The id is another one, or is missing.
        ("https://careers.example/jobs?id=3", None),
        ("https://careers.example/jobs?id=22", None),
        ("https://careers.example/jobs", None),
        ("https://jobs.example/11", None),
        ("https://jobs.example", None),
        // Two jobs fit.
        ("https://twins.example/job?from=x", None),
    ] {
        assert_eq!(found(link).as_deref(), expected, "{link}");
    }
}

#[test]
fn a_posting_knows_its_application_and_has_only_one() {
    let mut store = Store::in_memory().unwrap();
    store
        .record_board(BOARD, &[posting("1", "Nurse")], true, days_ago(1))
        .unwrap();
    let job = store.jobs(&JobQuery::default()).unwrap().items[0].id;
    let mut linked = draft("Acme", "Nurse", Stage::Saved);
    linked.job_id = Some(job);
    let first = store.add_application(&linked, days_ago(1)).unwrap();
    assert_eq!(
        store.job(job).unwrap().unwrap().application_id,
        Some(first.id)
    );

    assert!(matches!(
        store.add_application(&linked, days_ago(1)),
        Err(StoreError::Conflict(_))
    ));
    linked.notes = "Still the same one".into();
    change(&mut store, first.id, &linked, days_ago(0)).unwrap();

    linked.job_id = Some(99);
    assert!(matches!(
        store.add_application(&linked, days_ago(1)),
        Err(StoreError::NotFound("job"))
    ));
    assert_eq!(store.applications().unwrap().len(), 1);

    store.delete_application(first.id, days_ago(0)).unwrap();
    assert_eq!(store.job(job).unwrap().unwrap().application_id, None);
}

#[test]
fn incomplete_or_unsafe_applications_are_refused() {
    let mut store = Store::in_memory().unwrap();
    let mut script = draft("Acme", "Nurse", Stage::Saved);
    script.url = "javascript:alert(1)".into();
    for bad in [
        draft(" ", "Nurse", Stage::Saved),
        draft("Acme", "", Stage::Saved),
        script,
    ] {
        assert!(matches!(
            store.add_application(&bad, days_ago(1)),
            Err(StoreError::Invalid(_))
        ));
    }
    assert_eq!(store.applications().unwrap(), vec![]);
}

#[test]
fn a_deleted_application_is_gone_everywhere() {
    let mut store = Store::in_memory().unwrap();
    let id = store
        .add_application(&draft("Acme", "Nurse", Stage::Applied), days_ago(1))
        .unwrap()
        .id;
    store.delete_application(id, days_ago(1)).unwrap();
    assert_eq!(store.applications().unwrap(), vec![]);
    for result in [
        store.history(id).map(|_| ()),
        store.delete_application(id, days_ago(1)),
        change(
            &mut store,
            id,
            &draft("Acme", "Nurse", Stage::Offer),
            days_ago(0),
        )
        .map(|_| ()),
    ] {
        assert!(matches!(result, Err(StoreError::NotFound("application"))));
    }
}

// Overview

#[test]
fn an_empty_search_has_an_overview_without_made_up_rates() {
    let overview = Store::in_memory().unwrap().overview(today()).unwrap();
    assert_eq!(overview.stages.len(), Stage::ALL.len());
    assert!(overview.stages.iter().all(|count| count.count == 0));
    assert_eq!(overview.rates.response, None);
    assert_eq!(overview.weeks.len(), 12);
}

#[test]
fn the_funnel_counts_the_furthest_stage_ever_reached() {
    let mut store = Store::in_memory().unwrap();
    let paths: [&[Stage]; 6] = [
        &[Stage::Saved],
        &[Stage::Saved, Stage::Withdrawn],
        &[Stage::Applied],
        &[Stage::Rejected],
        &[Stage::Applied, Stage::Interview, Stage::Rejected],
        &[Stage::Applied, Stage::Offer, Stage::Accepted],
    ];
    for path in paths {
        let mut edited = draft("Acme", "Nurse", path[0]);
        let id = store.add_application(&edited, days_ago(2)).unwrap().id;
        for stage in &path[1..] {
            edited.stage = *stage;
            change(&mut store, id, &edited, days_ago(1)).unwrap();
        }
    }
    let overview = store.overview(today()).unwrap();
    let funnel: Vec<_> = overview
        .funnel
        .iter()
        .map(|step| (step.stage, step.count))
        .collect();
    assert_eq!(
        funnel,
        [
            (Stage::Saved, 6),
            (Stage::Applied, 4),
            (Stage::Assessment, 2),
            (Stage::Interview, 2),
            (Stage::Offer, 1),
            (Stage::Accepted, 1),
        ]
    );
    let now: Vec<_> = overview.stages.iter().map(|step| step.count).collect();
    assert_eq!(now, [1, 1, 0, 0, 0, 1, 2, 1]);
    assert_eq!(overview.rates.response, Some(0.75));
    assert_eq!(overview.rates.interview, Some(0.5));
    assert_eq!(overview.rates.offer, Some(0.25));
}

#[test]
fn an_undone_move_never_happened_and_a_move_back_did() {
    let mut store = Store::in_memory().unwrap();
    let saved = draft("Acme", "Nurse", Stage::Saved);
    let id = store.add_application(&saved, days_ago(4)).unwrap().id;
    let before = store.overview(today()).unwrap();

    let mut offer = saved.clone();
    offer.stage = Stage::Offer;
    let moved = change(&mut store, id, &offer, days_ago(3)).unwrap();
    assert_eq!(store.overview(today()).unwrap().rates.offer, Some(1.0));
    // Notes that were added since do not stand in the way.
    offer.notes = "Ask about shifts".into();
    let noted = change(&mut store, id, &offer, days_ago(2)).unwrap();
    let mut undo = ApplicationUpdate {
        draft: offer.clone(),
        updated_at: noted.updated_at,
        undoes: Some(moved.updated_at),
    };
    undo.draft.stage = Stage::Saved;
    store.update_application(id, &undo, days_ago(1)).unwrap();

    assert_eq!(store.history(id).unwrap().len(), 1);
    let after = store.overview(today()).unwrap();
    assert_eq!(after.funnel, before.funnel);
    assert_eq!(after.rates, before.rates);
    assert_eq!(after.weeks, before.weeks);

    change(&mut store, id, &offer, days_ago(1)).unwrap();
    change(&mut store, id, &undo.draft, days_ago(0)).unwrap();
    assert_eq!(store.history(id).unwrap().len(), 3);
    assert_eq!(store.overview(today()).unwrap().rates.offer, Some(1.0));
}

#[test]
fn only_the_newest_move_can_be_undone() {
    let mut store = Store::in_memory().unwrap();
    let applied = draft("Acme", "Nurse", Stage::Applied);
    let id = store.add_application(&applied, days_ago(5)).unwrap().id;
    let mut offer = applied.clone();
    offer.stage = Stage::Offer;
    let first = change(&mut store, id, &offer, days_ago(4)).unwrap();
    change(&mut store, id, &applied, days_ago(3)).unwrap();
    let again = change(&mut store, id, &offer, days_ago(2)).unwrap();
    let history = store.history(id).unwrap();

    // The stages fit, but the move it means is not the newest.
    let mut undo = ApplicationUpdate {
        draft: applied,
        updated_at: again.updated_at,
        undoes: Some(first.updated_at),
    };
    let refused = store.update_application(id, &undo, days_ago(1));
    assert!(matches!(refused, Err(StoreError::Conflict(_))));
    // It is the newest, but the page was older than the application.
    undo.undoes = Some(again.updated_at);
    undo.updated_at = first.updated_at;
    let refused = store.update_application(id, &undo, days_ago(1));
    assert!(matches!(refused, Err(StoreError::Conflict(_))));
    assert_eq!(store.applications().unwrap(), [again]);
    assert_eq!(store.history(id).unwrap(), history);
}

#[test]
fn due_and_stale_show_only_what_needs_attention() {
    let mut store = Store::in_memory().unwrap();
    let mut add = |company: &str, stage, applied: Option<i32>, next: Option<i32>| {
        let mut new = draft(company, "Nurse", stage);
        new.applied_on = applied.map(day);
        new.next_action_on = next.map(day);
        store.add_application(&new, days_ago(0)).unwrap().id
    };
    let overdue = add("Overdue", Stage::Applied, Some(30), Some(2));
    let due_today = add("Today", Stage::Saved, None, Some(0));
    add("Tomorrow", Stage::Applied, Some(30), Some(-1));
    add("Finished", Stage::Rejected, Some(30), Some(2));
    // Typed in today, but sent long ago.
    let quiet = add("Quiet", Stage::Applied, Some(14), None);
    let quieter = add("Quieter", Stage::Interview, Some(50), None);
    add("Recent", Stage::Applied, Some(13), None);
    add("Only saved", Stage::Saved, None, None);

    let overview = store.overview(today()).unwrap();
    let due: Vec<_> = overview.due.iter().map(|a| a.id).collect();
    assert_eq!(due, [overdue, due_today]);
    let stale: Vec<_> = overview
        .stale
        .iter()
        .map(|stale| (stale.application.id, stale.quiet_days))
        .collect();
    assert_eq!(stale, [(quieter, 50), (quiet, 14)]);
}

/// Mail from before an application is no news about it.
#[test]
fn silence_starts_no_earlier_than_the_application() {
    for (sent, quiet) in [(0, None), (2, None), (16, Some(16))] {
        let mut store = Store::in_memory().unwrap();
        let mut new = draft("Acme", "Nurse", Stage::Applied);
        new.applied_on = Some(day(sent));
        store.add_application(&new, days_ago(0)).unwrap();
        let old = Reply {
            received_at: days_ago(20),
            ..mail("Acme", "Your documents", Signal::Other)
        };
        store.queue_replies(&[old], days_ago(0)).unwrap();
        let days = |store: &Store| {
            let stale = store.overview(today()).unwrap().stale;
            stale.first().map(|stale| stale.quiet_days)
        };
        assert_eq!(days(&store), quiet, "sent {sent} days ago");
        let message = store.suggestions().unwrap()[0].id;
        store
            .decide(message, Decision::Dismiss, days_ago(0))
            .unwrap();
        assert_eq!(days(&store), quiet, "sent {sent} days ago");
    }
}

#[test]
fn an_application_with_a_next_step_is_not_stale_even_without_a_day() {
    let mut store = Store::in_memory().unwrap();
    let mut planned = draft("Acme", "Nurse", Stage::Applied);
    planned.applied_on = Some(day(60));
    planned.next_action = "Ask Imani about the rota".into();
    store.add_application(&planned, days_ago(60)).unwrap();
    assert_eq!(store.overview(today()).unwrap().stale, vec![]);
}

#[test]
fn an_application_withdrawn_after_it_was_sent_counts_as_sent() {
    let mut store = Store::in_memory().unwrap();
    let sent = ApplicationDraft {
        applied_on: Some(today()),
        ..draft("Acme", "Nurse", Stage::Withdrawn)
    };
    store.add_application(&sent, days_ago(0)).unwrap();
    let mut saved = draft("Globex", "Nurse", Stage::Saved);
    let id = store.add_application(&saved, days_ago(2)).unwrap().id;
    saved.stage = Stage::Withdrawn;
    saved.applied_on = Some(today());
    change(&mut store, id, &saved, days_ago(0)).unwrap();
    let never_sent = draft("Initech", "Nurse", Stage::Withdrawn);
    store.add_application(&never_sent, days_ago(0)).unwrap();

    let overview = store.overview(today()).unwrap();
    assert_eq!(overview.funnel[1].count, 2);
    assert_eq!(overview.weeks[11].applied, 2);
    assert_eq!(overview.rates.response, Some(0.0));
}

#[test]
fn a_change_of_stage_ends_the_silence() {
    let mut store = Store::in_memory().unwrap();
    let mut edited = draft("Acme", "Nurse", Stage::Applied);
    edited.applied_on = Some(day(60));
    let id = store.add_application(&edited, days_ago(60)).unwrap().id;
    edited.stage = Stage::Interview;
    change(&mut store, id, &edited, days_ago(3)).unwrap();
    assert_eq!(store.overview(today()).unwrap().stale, vec![]);
}

#[test]
fn weeks_start_on_monday_and_count_sent_applications() {
    let mut store = Store::in_memory().unwrap();
    let wednesday: Date = "2026-06-10".parse().unwrap();
    for (stage, applied_on) in [
        (Stage::Applied, "2026-06-08"),
        (Stage::Rejected, "2026-06-10"),
        (Stage::Applied, "2026-06-07"),
        (Stage::Applied, "2026-03-22"),
        (Stage::Saved, "2026-06-10"),
    ] {
        let mut sent = draft("Acme", "Nurse", stage);
        sent.applied_on = Some(applied_on.parse().unwrap());
        store.add_application(&sent, days_ago(1)).unwrap();
    }
    let weeks = store.overview(wednesday).unwrap().weeks;
    let ends: Vec<_> = weeks[9..]
        .iter()
        .map(|week| (week.starts_on.to_string(), week.applied))
        .collect();
    assert_eq!(
        ends,
        [
            ("2026-05-25".into(), 0),
            ("2026-06-01".into(), 1),
            ("2026-06-08".into(), 2),
        ]
    );
    assert_eq!(weeks[0].starts_on.to_string(), "2026-03-23");
    assert_eq!(weeks.iter().map(|week| week.applied).sum::<u32>(), 3);
}

// Email

#[test]
fn a_message_is_queued_once_even_after_a_decision() {
    let mut store = Store::in_memory().unwrap();
    let message = reply("<1@x>", "Acme", "hr@acme.example", "Hi", Signal::Other);
    let twice = [message.clone(), message.clone()];
    assert_eq!(store.queue_replies(&twice, days_ago(1)).unwrap(), 1);
    assert_eq!(store.queue_replies(&twice, days_ago(1)).unwrap(), 0);
    let id = store.suggestions().unwrap()[0].id;
    store.decide(id, Decision::Dismiss, days_ago(0)).unwrap();
    assert_eq!(store.queue_replies(&[message], days_ago(0)).unwrap(), 0);
    assert_eq!(store.suggestions().unwrap(), vec![]);
}

#[test]
fn a_company_is_found_by_whole_words_in_the_sender_or_subject() {
    let applied = [("Arc Foods Ltd", "Cook", Stage::Applied)];
    let found = (
        Some("Arc Foods Ltd: Cook".to_owned()),
        Some(Stage::Interview),
    );
    for (from_name, subject) in [
        ("ARC Foods Careers", "Next steps"),
        ("Jo Bloggs", "Interview with Arc Foods"),
        ("Arc Foods via Greenhouse", "Next steps"),
    ] {
        let message = reply("1", from_name, "x@lever.co", subject, Signal::Interview);
        assert_eq!(suggested(&applied, message), found, "{from_name}");
    }
    for (from_name, subject) in [("Marc Foodstore", "Arc welding"), ("", "Arc and Foods")] {
        let message = reply("1", from_name, "x@lever.co", subject, Signal::Interview);
        assert_eq!(suggested(&applied, message), (None, None), "{from_name}");
    }
}

#[test]
fn the_domain_helps_only_when_it_belongs_to_the_company() {
    let message = |address: &str| reply("1", "", address, "Your interview", Signal::Interview);
    let about = |company: &str, address: &str| {
        suggested(&[(company, "Cook", Stage::Applied)], message(address)).0
    };
    assert!(about("Blue Harbor", "jobs@mail.blue-harbor.example").is_some());
    assert!(about("Blue Harbor", "jobs@blueharbor.co.uk").is_some());
    assert!(about("Blue Harbor", "jobs@notblueharbor.example").is_none());
    // These belong to everyone.
    assert!(about("Greenhouse", "no-reply@greenhouse.io").is_none());
    assert!(about("Lever", "no-reply@hire.lever.co").is_none());
    assert!(about("Gmail", "someone@gmail.com").is_none());
}

#[test]
fn the_name_counts_for_more_than_the_domain() {
    let applications = [
        ("Acme", "Cook", Stage::Applied),
        ("Globex", "Cook", Stage::Applied),
    ];
    let message = reply("1", "Globex", "hr@acme.example", "Hello", Signal::Interview);
    assert_eq!(
        suggested(&applications, message).0.as_deref(),
        Some("Globex: Cook")
    );
}

#[test]
fn equal_matches_are_left_for_the_user() {
    let applications = [
        ("Acme", "Cook", Stage::Applied),
        ("Acme", "Head Cook", Stage::Applied),
        ("Acme Health", "Nurse", Stage::Applied),
    ];
    let about = |from: &str, subject: &str| {
        suggested(
            &applications,
            reply("1", from, "hr@mail.example", subject, Signal::Interview),
        )
    };
    assert_eq!(about("Acme", "Your application"), (None, None));
    assert_eq!(
        about("Acme", "Your Head Cook application").0.as_deref(),
        Some("Acme: Head Cook")
    );
    assert_eq!(
        about("Acme Health", "Your application").0.as_deref(),
        Some("Acme Health: Nurse")
    );
}

#[test]
fn nothing_is_proposed_backwards_or_out_of_a_closed_stage() {
    let proposed = |stage, signal| {
        let message = reply("1", "Acme", "hr@acme.example", "Hello", signal);
        let (about, proposed) = suggested(&[("Acme", "Cook", stage)], message);
        assert!(about.is_some());
        proposed
    };
    assert_eq!(
        proposed(Stage::Saved, Signal::Received),
        Some(Stage::Applied)
    );
    assert_eq!(
        proposed(Stage::Offer, Signal::Rejection),
        Some(Stage::Rejected)
    );
    assert_eq!(proposed(Stage::Interview, Signal::Received), None);
    assert_eq!(proposed(Stage::Interview, Signal::Interview), None);
    assert_eq!(proposed(Stage::Applied, Signal::Other), None);
    for closed in [Stage::Accepted, Stage::Rejected, Stage::Withdrawn] {
        for signal in [Signal::Offer, Signal::Rejection, Signal::Interview] {
            assert_eq!(proposed(closed, signal), None);
        }
    }
}

/// A store with one application and two messages about it: one that says it
/// arrived, and one that proposes an interview.
fn with_two_messages() -> (Store, Application, i64, i64) {
    let mut store = Store::in_memory().unwrap();
    let application = store
        .add_application(&draft("Acme", "Cook", Stage::Saved), days_ago(9))
        .unwrap();
    let message = |id, signal| reply(id, "Acme", "hr@acme.example", "Hello", signal);
    store
        .queue_replies(
            &[
                message("1", Signal::Received),
                message("2", Signal::Interview),
            ],
            days_ago(2),
        )
        .unwrap();
    let suggestions = store.suggestions().unwrap();
    let find = |id: &str| {
        let suggestion = suggestions.iter().find(|s| s.reply.message_id == id);
        suggestion.unwrap().id
    };
    let (received, interview) = (find("1"), find("2"));
    (store, application, received, interview)
}

#[test]
fn approving_moves_the_application_and_says_email_did_it() {
    let (mut store, application, received, _) = with_two_messages();
    let approve = Decision::Approve {
        application_id: application.id,
        stage: Stage::Applied,
    };
    store.decide(received, approve, days_ago(1)).unwrap();

    let moved = store.applications().unwrap().remove(0);
    assert_eq!(moved.draft.stage, Stage::Applied);
    assert_eq!(moved.draft.applied_on, Some(day(3)), "the day it arrived");
    assert_eq!(moved.updated_at, days_ago(1));
    let last = store.history(application.id).unwrap().pop().unwrap();
    assert_eq!(
        last,
        StageChange {
            from: Some(Stage::Saved),
            to: Stage::Applied,
            at: days_ago(1),
            by_email: true
        }
    );
    assert!(matches!(
        store.decide(received, approve, days_ago(0)),
        Err(StoreError::Conflict(_))
    ));
}

#[test]
fn a_later_decision_cannot_undo_progress() {
    let (mut store, application, received, interview) = with_two_messages();
    let to = |stage| Decision::Approve {
        application_id: application.id,
        stage,
    };
    store
        .decide(interview, to(Stage::Interview), days_ago(1))
        .unwrap();
    let waiting = store.suggestions().unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].proposed_stage, None);

    // A page opened earlier may still offer the old proposal.
    let refused = store.decide(received, to(Stage::Applied), days_ago(0));
    assert!(matches!(refused, Err(StoreError::Conflict(_))));
    assert_eq!(
        store.applications().unwrap()[0].draft.stage,
        Stage::Interview
    );
    assert_eq!(store.history(application.id).unwrap().len(), 2);
    assert_eq!(store.suggestions().unwrap().len(), 1, "still undecided");

    // Keeping the stage is fine, and leaves no trace in the history.
    store
        .decide(received, to(Stage::Interview), days_ago(0))
        .unwrap();
    assert_eq!(store.history(application.id).unwrap().len(), 2);
    assert_eq!(store.suggestions().unwrap(), vec![]);
}

#[test]
fn a_decision_about_something_missing_changes_nothing() {
    let (mut store, _, received, _) = with_two_messages();
    let approve = Decision::Approve {
        application_id: 99,
        stage: Stage::Applied,
    };
    assert!(matches!(
        store.decide(received, approve, days_ago(0)),
        Err(StoreError::NotFound("application"))
    ));
    assert_eq!(store.suggestions().unwrap().len(), 2);
    assert!(matches!(
        store.decide(99, Decision::Dismiss, days_ago(0)),
        Err(StoreError::NotFound("message"))
    ));
}

// Settings and the file

#[test]
fn settings_are_kept_by_key() {
    let mut store = Store::in_memory().unwrap();
    assert_eq!(store.get::<String>("cv").unwrap(), None);
    store.put("cv", &"first").unwrap();
    store.put("cv", &"second").unwrap();
    assert_eq!(store.get::<String>("cv").unwrap().unwrap(), "second");
    assert!(matches!(
        store.get::<u32>("cv"),
        Err(StoreError::Setting { .. })
    ));

    for key in ["board:b", "board:a", "board_read:a", "%"] {
        store.put(key, &key).unwrap();
    }
    let boards = store.list::<String>("board:").unwrap();
    let keys: Vec<_> = boards.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(keys, ["a", "b"]);

    store.remove("cv").unwrap();
    store.remove("cv").unwrap();
    assert_eq!(store.get::<String>("cv").unwrap(), None);
}

#[test]
fn everything_is_still_there_after_closing() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("jobhelm.db");
    let mut store = Store::open(&path).unwrap();
    store
        .record_board(BOARD, &[posting("1", "Nurse")], true, days_ago(2))
        .unwrap();
    let application = store
        .add_application(&draft("Acme", "Nurse", Stage::Applied), days_ago(1))
        .unwrap();
    store.put("theme", &"light").unwrap();
    drop(store);

    let store = Store::open(&path).unwrap();
    assert_eq!(titles(&store, &JobQuery::default()), ["Nurse"]);
    assert_eq!(store.applications().unwrap(), [application]);
    assert_eq!(store.get::<String>("theme").unwrap().unwrap(), "light");
}

#[test]
fn two_open_copies_see_each_others_changes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("jobhelm.db");
    let mut first = Store::open(&path).unwrap();
    let mut second = Store::open(&path).unwrap();
    first
        .add_application(&draft("Acme", "Nurse", Stage::Applied), days_ago(1))
        .unwrap();
    second
        .add_application(&draft("Globex", "Cook", Stage::Applied), days_ago(1))
        .unwrap();
    assert_eq!(first.applications().unwrap().len(), 2);
}

#[test]
fn an_older_file_is_brought_up_to_date() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("jobhelm.db");
    // Version 0 is a file that was created but never set up.
    let old = rusqlite::Connection::open(&path).unwrap();
    old.pragma_update(None, "user_version", 0).unwrap();
    drop(old);
    Store::open(&path)
        .unwrap()
        .add_application(&draft("Acme", "Nurse", Stage::Applied), days_ago(1))
        .unwrap();
    let file = rusqlite::Connection::open(&path).unwrap();
    let version: i64 = file
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert!(version > 0);
}

#[test]
fn a_file_from_a_newer_version_is_refused_and_left_alone() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("jobhelm.db");
    drop(Store::open(&path).unwrap());
    let file = rusqlite::Connection::open(&path).unwrap();
    file.pragma_update(None, "user_version", 999).unwrap();
    drop(file);
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(Store::open(&path), Err(StoreError::TooNew)));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn a_backup_is_a_complete_copy_and_never_overwrites() {
    let directory = tempfile::tempdir().unwrap();
    let copy = directory.path().join("copy.db");
    let mut store = Store::open(&directory.path().join("jobhelm.db")).unwrap();
    store
        .add_application(&draft("Acme", "Nurse", Stage::Applied), days_ago(1))
        .unwrap();
    store.backup(&copy).unwrap();
    let saved = Store::open(&copy).unwrap().applications().unwrap();
    assert_eq!(saved, store.applications().unwrap());

    for name in ["empty.txt", "letter.txt"] {
        let taken = directory.path().join(name);
        let content = if name == "empty.txt" { "" } else { "Dear Sam" };
        std::fs::write(&taken, content).unwrap();
        assert!(matches!(store.backup(&taken), Err(StoreError::Conflict(_))));
        assert_eq!(std::fs::read_to_string(&taken).unwrap(), content);
    }
    let missing = directory.path().join("no such folder").join("copy.db");
    assert!(matches!(store.backup(&missing), Err(StoreError::File(_))));
}

#[test]
fn the_store_can_move_between_threads() {
    fn assert_send<T: Send>() {}
    assert_send::<Store>();
}

// Pay and jobs the user adds

#[test]
fn only_published_pay_is_shown_and_can_be_asked_for() {
    let mut store = Store::in_memory().unwrap();
    let published = Posting {
        pay: Some("GBP 28,000 to 32,000 a year".into()),
        ..posting("1", "Nurse")
    };
    let described = Posting {
        description: "Salary: £28,000 - £32,000 per year".into(),
        ..posting("2", "Cook")
    };
    store
        .record_board(BOARD, &[published.clone(), described], true, days_ago(2))
        .unwrap();
    let states_pay = JobQuery {
        states_pay: true,
        ..JobQuery::default()
    };
    let page = store.jobs(&states_pay).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].posting.title, "Nurse");
    assert_eq!(page.items[0].posting.pay, published.pay);

    let unpublished = Posting {
        pay: None,
        ..published
    };
    store
        .record_board(BOARD, &[unpublished], false, days_ago(1))
        .unwrap();
    assert_eq!(store.jobs(&states_pay).unwrap().total, 0);
}

#[test]
fn jobs_can_be_limited_to_locations() {
    let mut store = Store::in_memory().unwrap();
    let at = |id: &str, location: &str| Posting {
        location: location.into(),
        workplace: None,
        ..posting(id, id)
    };
    let remote = Posting {
        workplace: Some(Workplace::Remote),
        ..at("d", "Leeds")
    };
    let postings = [
        at("a", "Leeds"),
        at("b", "York, \"Centre\""),
        at("c", ""),
        remote,
    ];
    store
        .record_board(BOARD, &postings, true, days_ago(1))
        .unwrap();
    let mut locations = store.locations().unwrap();
    locations.sort_by_key(|(location, workplace)| (location.clone(), workplace.is_some()));
    let found: Vec<_> = locations
        .iter()
        .map(|(location, workplace)| (location.as_str(), *workplace))
        .collect();
    let leeds_from_afar = ("Leeds", Some(Workplace::Remote));
    assert_eq!(
        found,
        [
            ("", None),
            ("Leeds", None),
            leeds_from_afar,
            ("York, \"Centre\"", None)
        ]
    );
    let list = |names: &[&str]| {
        names
            .iter()
            .map(|name| ((*name).to_owned(), None))
            .collect()
    };
    let places = |sure: &[&str], unclear: &[&str]| JobQuery {
        locations: Some(Locations {
            sure: list(sure),
            unclear: list(unclear),
            elsewhere: Vec::new(),
        }),
        ..JobQuery::default()
    };
    let within = |names: &[&str]| places(names, &[]);
    assert_eq!(titles(&store, &places(&["Leeds"], &[""])), ["a", "c"]);
    let first = JobQuery {
        limit: 1,
        ..places(&["Leeds"], &[""])
    };
    assert_eq!(titles(&store, &first), ["a"], "what is sure comes first");
    assert_eq!(
        titles(&store, &within(&["York, \"Centre\"", ""])),
        ["c", "b"]
    );
    assert_eq!(titles(&store, &within(&[])), [""; 0]);
    let only_remote = JobQuery {
        locations: Some(Locations {
            sure: vec![("Leeds".into(), Some(Workplace::Remote))],
            unclear: Vec::new(),
            elsewhere: Vec::new(),
        }),
        ..JobQuery::default()
    };
    assert_eq!(titles(&store, &only_remote), ["d"]);
}

#[test]
fn an_added_job_stays_and_can_be_removed_until_it_is_applied_for() {
    let mut store = Store::in_memory().unwrap();
    let mine = Posting {
        source: "manual".into(),
        ..posting("1", "Nurse")
    };
    let (job, new) = store.add_job(&mine, days_ago(3)).unwrap();
    assert!(new);
    let (again, new) = store.add_job(&mine, days_ago(2)).unwrap();
    assert_eq!((again.id, new), (job.id, false));
    store.record_board(BOARD, &[], true, days_ago(1)).unwrap();
    assert_eq!(titles(&store, &JobQuery::default()), ["Nurse"]);

    let mut linked = draft("Acme", "Nurse", Stage::Saved);
    linked.job_id = Some(job.id);
    let application = store.add_application(&linked, days_ago(1)).unwrap();
    assert!(matches!(
        store.delete_job(job.id, "manual", again.described_at),
        Err(StoreError::Conflict(_))
    ));
    store
        .delete_application(application.id, application.updated_at)
        .unwrap();
    assert!(matches!(
        store.delete_job(job.id, BOARD, again.described_at),
        Err(StoreError::NotFound(_))
    ));
    // The first page shows the text from before it was added again.
    for stale in [None, job.described_at] {
        assert!(matches!(
            store.delete_job(job.id, "manual", stale),
            Err(StoreError::Conflict(_))
        ));
    }
    store
        .delete_job(job.id, "manual", again.described_at)
        .unwrap();
    assert_eq!(store.job(job.id).unwrap(), None);
}

#[test]
fn a_job_added_from_an_unwatched_board_stays_open() {
    let mut store = Store::in_memory().unwrap();
    let all = [posting("1", "Nurse"), posting("2", "Cook")];
    store
        .record_unwatched(BOARD, &all, true, None, days_ago(3))
        .unwrap();
    assert_eq!(titles(&store, &JobQuery::default()), [""; 0]);
    store.add_job(&all[0], days_ago(3)).unwrap();

    // Read again for another job, after the first one was taken down.
    store
        .record_unwatched(BOARD, &all[1..], true, Some(days_ago(3)), days_ago(1))
        .unwrap();
    assert_eq!(titles(&store, &JobQuery::default()), ["Nurse"]);
    store.reopen_board(BOARD, days_ago(1)).unwrap();
    assert_eq!(titles(&store, &JobQuery::default()).len(), 2);
}

#[test]
fn a_description_is_asked_for_once_at_a_time() {
    let mut store = Store::in_memory().unwrap();
    store
        .record_board(BOARD, &[posting("1", "Nurse")], true, days_ago(9))
        .unwrap();
    let id = store.jobs(&JobQuery::default()).unwrap().items[0].id;
    let minute = SignedDuration::from_mins(1);
    let at = days_ago(1);
    assert!(store.claim_description(id, minute, at).unwrap());
    let soon = at + SignedDuration::from_secs(59);
    assert!(!store.claim_description(id, minute, soon).unwrap());
    let later = at + SignedDuration::from_secs(61);
    assert!(store.claim_description(id, minute, later).unwrap());
    // The clock was ahead then, and is right now.
    assert!(store.claim_description(id, minute, days_ago(2)).unwrap());
    assert!(!store.claim_description(id + 1, minute, later).unwrap());
}

// People

fn person(name: &str, company: &str) -> PersonDraft {
    PersonDraft {
        name: name.into(),
        company: company.into(),
        known_from: "School".into(),
        ..PersonDraft::default()
    }
}

#[test]
fn people_are_found_by_company_however_it_is_written() {
    let mut store = Store::in_memory().unwrap();
    let ana = store
        .add_person(&person(" Ana ", "Acme Foods Ltd"), days_ago(2))
        .unwrap();
    store
        .add_person(&person("Ben", "Globex"), days_ago(2))
        .unwrap();
    store.add_person(&person("Cem", ""), days_ago(2)).unwrap();
    assert_eq!(ana.draft.name, "Ana");
    for company in ["ACME FOODS", "acme-foods, Inc."] {
        assert_eq!(
            store.people_at(company).unwrap(),
            vec![ana.clone()],
            "{company}"
        );
    }
    for company in ["Acme", "Foods", "", "Ltd"] {
        assert_eq!(store.people_at(company).unwrap(), [], "{company}");
    }

    let moved = store
        .update_person(
            ana.id,
            &person("Ana", "Globex"),
            ana.updated_at,
            days_ago(1),
        )
        .unwrap();
    assert_eq!(moved.updated_at, days_ago(1));
    let stale = store.update_person(ana.id, &person("Anna", ""), ana.updated_at, days_ago(0));
    assert!(matches!(stale, Err(StoreError::Conflict(_))));
    let names: Vec<_> = store.people_at("globex").unwrap();
    assert_eq!(names.len(), 2);
    assert!(matches!(
        store.add_person(&person(" ", "Acme"), days_ago(1)),
        Err(StoreError::Invalid(_))
    ));
    assert!(matches!(
        store.delete_person(ana.id, ana.updated_at),
        Err(StoreError::Conflict(_))
    ));
    store.delete_person(ana.id, moved.updated_at).unwrap();
    for missing in [
        store.delete_person(ana.id, moved.updated_at),
        store
            .update_person(ana.id, &person("Ana", ""), days_ago(1), days_ago(0))
            .map(drop),
    ] {
        assert!(matches!(missing, Err(StoreError::NotFound("person"))));
    }
    assert_eq!(store.people().unwrap().len(), 2);
}

#[test]
fn a_referral_is_mentioned_once_after_a_week() {
    let mut store = Store::in_memory().unwrap();
    let ana = store
        .add_person(&person("Ana", "Acme"), days_ago(30))
        .unwrap()
        .id;
    let mut edited = draft("Acme", "Nurse", Stage::Applied);
    let id = store.add_application(&edited, days_ago(30)).unwrap().id;
    let waiting = |store: &Store| store.overview(today()).unwrap().follow_ups.len();

    let linked = store.link_person(ana, id, days_ago(0)).unwrap();
    assert_eq!(linked.links[0].asked_on, None);
    assert_eq!(waiting(&store), 0);
    for (days, shown) in [(6, 0), (7, 1), (21, 1), (22, 0)] {
        store
            .set_asked(ana, id, Some(day(days)), days_ago(0))
            .unwrap();
        assert_eq!(waiting(&store), shown, "{days} days");
    }

    store.set_asked(ana, id, Some(day(8)), days_ago(0)).unwrap();
    let follow_up = store.overview(today()).unwrap().follow_ups.remove(0);
    assert_eq!(
        (follow_up.name.as_str(), follow_up.asked_on),
        ("Ana", day(8))
    );
    store.link_person(ana, id, days_ago(0)).unwrap();
    assert_eq!(waiting(&store), 1, "linking again changes nothing");
    store.finish_follow_up(ana, id).unwrap();
    assert_eq!(waiting(&store), 0);
    store.set_asked(ana, id, Some(day(8)), days_ago(0)).unwrap();
    assert_eq!(
        waiting(&store),
        0,
        "saving the same date does not bring it back"
    );

    store.set_asked(ana, id, Some(day(9)), days_ago(0)).unwrap();
    edited.stage = Stage::Interview;
    change(&mut store, id, &edited, days_ago(0)).unwrap();
    assert_eq!(waiting(&store), 0, "there is nothing left to ask for");

    let seen = store.people().unwrap()[0].updated_at;
    assert!(matches!(
        store.unlink_person(ana, id, days_ago(30), days_ago(0)),
        Err(StoreError::Conflict(_))
    ));
    store.unlink_person(ana, id, seen, days_ago(0)).unwrap();
    assert_eq!(store.people().unwrap()[0].links, []);
    assert!(matches!(
        store.finish_follow_up(ana, id),
        Err(StoreError::NotFound(_))
    ));
    store.link_person(ana, id, days_ago(0)).unwrap();
    let now = store.applications().unwrap()[0].updated_at;
    store.delete_application(id, now).unwrap();
    assert_eq!(store.people().unwrap()[0].links, []);
}

// Ways of finding jobs

/// Adds applications that were sent a while ago, some of which got an interview.
fn found(store: &mut Store, way: FoundThrough, sent: u32, interviews: u32) {
    for number in 0..sent {
        let stage = if number < interviews {
            Stage::Interview
        } else {
            Stage::Applied
        };
        let mut new = draft("Acme", &format!("{way:?} {number}"), stage);
        new.applied_on = Some(day(40));
        new.found_through = Some(way);
        store.add_application(&new, days_ago(1)).unwrap();
    }
}

#[test]
fn a_handful_of_applications_proves_nothing() {
    let mut store = Store::in_memory().unwrap();
    found(&mut store, FoundThrough::Referral, 9, 9);
    found(&mut store, FoundThrough::JobBoard, 30, 0);
    let sources = store.overview(today()).unwrap().sources;
    assert_eq!(sources.verdict, SourceVerdict::NotEnough { needed: 10 });
    let shown: Vec<_> = sources
        .counts
        .iter()
        .map(|count| (count.found_through, count.applications, count.interviews))
        .collect();
    assert_eq!(
        shown,
        [
            (FoundThrough::JobBoard, 30, Some(0)),
            (FoundThrough::Referral, 9, None),
        ]
    );
}

#[test]
fn only_a_difference_beyond_chance_is_called_one() {
    let verdict = |referral: (u32, u32), board: (u32, u32)| {
        let mut store = Store::in_memory().unwrap();
        found(&mut store, FoundThrough::Referral, referral.0, referral.1);
        found(&mut store, FoundThrough::JobBoard, board.0, board.1);
        store.overview(today()).unwrap().sources.verdict
    };
    assert_eq!(verdict((10, 4), (20, 3)), SourceVerdict::NoClearDifference);
    assert_eq!(
        verdict((12, 9), (40, 2)),
        SourceVerdict::Clear {
            best: FoundThrough::Referral
        }
    );
}

#[test]
fn applications_that_are_still_waiting_do_not_count_against_a_way() {
    let mut store = Store::in_memory().unwrap();
    for (sent, stage) in [
        (20, Stage::Applied),
        (21, Stage::Applied),
        (1, Stage::Rejected),
    ] {
        let mut new = draft("Acme", &format!("{sent}"), stage);
        new.applied_on = Some(day(sent));
        new.found_through = Some(FoundThrough::Event);
        store.add_application(&new, days_ago(0)).unwrap();
    }
    let counts = store.overview(today()).unwrap().sources.counts;
    assert_eq!(counts[0].applications, 2);
}

// CVs

#[test]
fn one_cv_is_always_the_main_one() {
    let mut store = Store::in_memory().unwrap();
    assert_eq!(store.cv::<String>(None).unwrap(), None);
    let first = store
        .add_cv("Ward", "ward.pdf", &"text 1", days_ago(5))
        .unwrap();
    let second = store.add_cv("Ward", "", &"text 2", days_ago(4)).unwrap();
    assert!(first.is_main && !second.is_main);
    assert_eq!(second.name, "Ward 2");
    assert_eq!(store.cv::<String>(None).unwrap().unwrap().1, "text 1");
    assert_eq!(
        store.cv::<String>(Some(second.id)).unwrap().unwrap().1,
        "text 2"
    );

    let second = store.rename_cv(second.id, " Clinic ").unwrap();
    assert!(!second.is_main);
    let second = store.set_main_cv(second.id).unwrap();
    assert_eq!((second.name.as_str(), second.is_main), ("Clinic", true));
    assert!(matches!(
        store.rename_cv(second.id, "Ward"),
        Err(StoreError::Conflict(_))
    ));
    let names: Vec<_> = store.cvs().unwrap().into_iter().map(|cv| cv.name).collect();
    assert_eq!(names, ["Clinic", "Ward"]);

    store
        .replace_cv(second.id, "new.pdf", &"text 3", days_ago(4), days_ago(1))
        .unwrap();
    assert_eq!(store.cv::<String>(None).unwrap().unwrap().1, "text 3");
    let stale = store.replace_cv(second.id, "", &"x", days_ago(4), days_ago(0));
    assert!(matches!(stale, Err(StoreError::Conflict(_))));
    store.delete_cv(second.id, days_ago(1)).unwrap();
    assert!(store.cvs().unwrap()[0].is_main);
    assert!(matches!(
        store.cv::<String>(Some(second.id)),
        Err(StoreError::NotFound("CV"))
    ));
    store.delete_cv(first.id, first.changed_at).unwrap();
    assert_eq!(store.cvs().unwrap(), []);
}

#[test]
fn an_application_remembers_the_cv_that_was_sent() {
    let mut store = Store::in_memory().unwrap();
    let cv = store.add_cv("Ward", "", &"x", days_ago(5)).unwrap().id;
    let mut sent = draft("Acme", "Nurse", Stage::Applied);
    sent.cv_id = Some(cv);
    let id = store.add_application(&sent, days_ago(4)).unwrap().id;
    store.rename_cv(cv, "Hospital").unwrap();
    assert_eq!(store.cvs().unwrap()[0].applications, 1);
    store.delete_cv(cv, days_ago(5)).unwrap();
    let mut application = store.applications().unwrap().remove(0);
    assert_eq!(application.draft.cv_id, None);
    assert_eq!(application.cv_name.as_deref(), Some("Hospital"));

    application.draft.notes = "Called".into();
    let saved = change(&mut store, id, &application.draft, days_ago(3)).unwrap();
    assert_eq!(
        saved.cv_name.as_deref(),
        Some("Hospital"),
        "an edit keeps it"
    );

    sent.cv_id = Some(99);
    assert!(matches!(
        store.add_application(&sent, days_ago(1)),
        Err(StoreError::NotFound("CV"))
    ));
    let other = store.add_cv("Clinic", "", &"x", days_ago(2)).unwrap().id;
    application.draft.cv_id = Some(other);
    change(&mut store, id, &application.draft, days_ago(2)).unwrap();
    application.draft.cv_id = None;
    let cleared = change(&mut store, id, &application.draft, days_ago(1)).unwrap();
    assert_eq!(cleared.cv_name, None, "the user took it off");
}

// Importing

/// Applications from a file that say nothing more about themselves.
fn items(drafts: &[ApplicationDraft]) -> Vec<Imported> {
    let plain = |draft: &ApplicationDraft| Imported {
        draft: draft.clone(),
        before: None,
        anyway: false,
    };
    drafts.iter().map(plain).collect()
}

#[test]
fn an_import_leaves_out_what_is_there_and_is_undone_at_once() {
    let mut store = Store::in_memory().unwrap();
    let sent = |company: &str, role: &str, days: Option<i32>| {
        let mut new = draft(company, role, Stage::Applied);
        new.applied_on = days.map(day);
        new
    };
    store
        .add_application(&sent("Acme Ltd", "Nurse", Some(100)), days_ago(90))
        .unwrap();
    let mut linked = sent("Globex", "Cook", None);
    linked.url = "https://jobs.example/1/".into();
    let mut same_link = sent("GLOBEX Inc", "cook", None);
    same_link.url = "https://jobs.example/1".into();
    let rows = items(&[
        sent("ACME", "nurse", Some(99)),
        sent("Acme", "Nurse", Some(10)),
        sent("Acme", "Nurse", None),
        linked,
        same_link,
        sent("Initech", "Clerk", None),
    ]);
    let stored = Some(Duplicate::Stored);
    let expected = [
        stored,
        None,
        stored,
        None,
        Some(Duplicate::Earlier(3)),
        None,
    ];
    assert_eq!(
        store.duplicates(&rows.iter().collect::<Vec<_>>()).unwrap(),
        expected
    );

    let done = store.import("old.csv", &rows, days_ago(2)).unwrap();
    assert_eq!((done.added, done.duplicates), (3, 3));
    assert_eq!(store.applications().unwrap().len(), 4);
    let again = store.import("old.csv", &rows, days_ago(1)).unwrap();
    assert_eq!(
        again,
        ImportDone {
            id: None,
            added: 0,
            duplicates: 6
        }
    );
    let last = store.last_import().unwrap().unwrap();
    assert_eq!((Some(last.id), last.applications), (done.id, 3));

    // One of them has been worked on since.
    let applications = store.applications().unwrap();
    let clerk = applications
        .iter()
        .find(|a| a.draft.role == "Clerk")
        .unwrap();
    let mut edited = clerk.draft.clone();
    edited.notes = "They called".into();
    change(&mut store, clerk.id, &edited, days_ago(0)).unwrap();
    let undone = store.undo_import(last.id).unwrap();
    assert_eq!((undone.removed, undone.kept), (2, 1));
    assert_eq!(store.applications().unwrap().len(), 2);
    assert_eq!(store.last_import().unwrap(), None);
    assert!(matches!(
        store.undo_import(last.id),
        Err(StoreError::NotFound(_))
    ));
}

#[test]
fn imported_applications_without_a_day_are_in_no_week() {
    let mut store = Store::in_memory().unwrap();
    let today = day(0);
    let mut dated = draft("Dated", "Nurse", Stage::Applied);
    dated.applied_on = Some(today);
    let rows = items(&[
        draft("Undated", "Nurse", Stage::Applied),
        draft("Refused", "Nurse", Stage::Rejected),
        draft("Later", "Nurse", Stage::Saved),
        dated,
    ]);
    store.import("old.csv", &rows, days_ago(0)).unwrap();
    let counts = |store: &Store| {
        let overview = store.overview(today).unwrap();
        let sent: u32 = overview.weeks.iter().map(|week| week.applied).sum();
        (sent, overview.undated)
    };
    assert_eq!(counts(&store), (1, 2));

    // One that is sent from here on counts.
    let later = store.applications().unwrap();
    let later = later.iter().find(|a| a.draft.company == "Later").unwrap();
    let mut sent = later.draft.clone();
    sent.stage = Stage::Applied;
    change(&mut store, later.id, &sent, days_ago(0)).unwrap();
    assert_eq!(counts(&store), (2, 2));
}

#[test]
fn an_import_with_a_bad_row_adds_nothing() {
    let mut store = Store::in_memory().unwrap();
    let rows = items(&[
        draft("Acme", "Nurse", Stage::Applied),
        draft("", "Cook", Stage::Applied),
    ]);
    assert!(store.import("bad.csv", &rows, days_ago(1)).is_err());
    assert_eq!(store.applications().unwrap(), vec![]);
    assert_eq!(store.last_import().unwrap(), None);
}

/// `fixtures/first-release.db` was written by the version before people, pay,
/// and several CVs (commit 1e35ddf).
#[test]
fn a_file_from_the_first_version_keeps_everything() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("jobhelm.db");
    std::fs::copy("tests/fixtures/first-release.db", &path).unwrap();
    let mut store = Store::open(&path).unwrap();

    let jobs = store.jobs(&JobQuery::default()).unwrap();
    assert_eq!(jobs.total, 2);
    let nurse = store.job_by_url("https://jobs.example/1").unwrap().unwrap();
    assert_eq!(nurse.posting.pay, None);
    let application = store.applications().unwrap().remove(0);
    assert_eq!(application.draft.job_id, Some(nurse.id));
    assert_eq!(application.draft.stage, Stage::Interview);
    assert_eq!(application.draft.next_action, "Call back");
    assert_eq!(application.draft.notes, "Ask about shifts");
    assert_eq!(application.draft.found_through, None);
    assert_eq!(store.history(application.id).unwrap().len(), 2);
    let suggestion = store.suggestions().unwrap().remove(0);
    assert_eq!(suggestion.proposed_stage, Some(Stage::Offer));
    let board: serde_json::Value = store.get("board:greenhouse:acme").unwrap().unwrap();
    assert_eq!(board["company"], "Acme");

    let (cv, content) = store.cv::<serde_json::Value>(None).unwrap().unwrap();
    assert_eq!((cv.name.as_str(), cv.is_main), ("sam.pdf", true));
    assert_eq!(content["text"], "Sam Ruiz");
    assert_eq!(store.get::<serde_json::Value>("cv").unwrap(), None);

    // Reading its board again finds nothing to change.
    let listed: Vec<Posting> = jobs.items.into_iter().map(|job| job.posting).collect();
    let outcome = store.record_board("greenhouse:acme", &listed, true, days_ago(0));
    assert_eq!(outcome.unwrap(), BoardOutcome::default());
}

#[test]
fn a_file_from_the_first_version_can_be_backed_up_and_restored() {
    let directory = tempfile::tempdir().unwrap();
    let at = |name: &str| directory.path().join(name);
    std::fs::copy("tests/fixtures/first-release.db", at("jobhelm.db")).unwrap();
    let mut store = Store::open(&at("jobhelm.db")).unwrap();
    let before = (
        store.applications().unwrap(),
        store.jobs(&JobQuery::default()).unwrap(),
        store.history(1).unwrap(),
        store.suggestions().unwrap(),
    );
    store.backup(&at("backup.db")).unwrap();
    let newer = store
        .add_application(&draft("Beta", "Cook", Stage::Saved), days_ago(0))
        .unwrap();

    let mut as_is = |_: &mut Store| Ok(());
    let done = store
        .restore(&at("backup.db"), directory.path(), &mut as_is, days_ago(0))
        .unwrap();
    let after = (
        store.applications().unwrap(),
        store.jobs(&JobQuery::default()).unwrap(),
        store.history(1).unwrap(),
        store.suggestions().unwrap(),
    );
    assert_eq!(after, before);

    store
        .restore(&done.previous, directory.path(), &mut as_is, days_ago(0))
        .unwrap();
    assert!(store.applications().unwrap().contains(&newer));
}

#[test]
fn a_file_from_the_first_version_never_uses_an_id_again() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("jobhelm.db");
    std::fs::copy("tests/fixtures/first-release.db", &path).unwrap();
    let mut store = Store::open(&path).unwrap();
    let nurse = store.applications().unwrap().remove(0);
    store
        .delete_application(nurse.id, nurse.updated_at)
        .unwrap();
    let next = store
        .add_application(&draft("Beta", "Cook", Stage::Saved), days_ago(0))
        .unwrap();
    assert_ne!(next.id, nurse.id);

    let mine = Posting {
        source: "added".into(),
        ..posting("1", "Cashier")
    };
    let (first, _) = store.add_job(&mine, days_ago(1)).unwrap();
    let described_at = first.described_at;
    store.delete_job(first.id, "added", described_at).unwrap();
    let (second, _) = store.add_job(&mine, days_ago(0)).unwrap();
    assert_ne!(second.id, first.id);
}

#[test]
fn notes_stay_with_their_cv() {
    let mut store = Store::in_memory().unwrap();
    let cv = store.add_cv("Ward", "", &"x", days_ago(9)).unwrap().id;
    let other = store.add_cv("Clinic", "", &"x", days_ago(9)).unwrap().id;
    let question = "What got better because of you?";
    let first = store
        .set_cv_answer(cv, question, " Fewer falls ", None, days_ago(5))
        .unwrap()
        .unwrap();
    assert_eq!(first.answer, "Fewer falls");
    assert_eq!(store.cv_answers(cv).unwrap(), vec![first.clone()]);
    assert_eq!(store.cv_answers(other).unwrap(), vec![]);

    let seen = Some(first.updated_at);
    store
        .set_cv_answer(cv, question, "Second", seen, days_ago(4))
        .unwrap();
    for stale in [None, seen] {
        let refused = store.set_cv_answer(cv, question, "Old page", stale, days_ago(3));
        assert!(matches!(refused, Err(StoreError::Conflict(_))), "{stale:?}");
    }
    let gone = store.set_cv_answer(cv, question, " ", Some(days_ago(4)), days_ago(2));
    assert_eq!(gone.unwrap(), None);
    store
        .set_cv_answer(cv, question, "Again", None, days_ago(1))
        .unwrap();
    let info = store.cvs().unwrap().remove(0);
    assert_eq!(info.changed_at, days_ago(1), "the note is newer");
    assert!(matches!(
        store.delete_cv(cv, info.updated_at),
        Err(StoreError::Conflict(_))
    ));
    store.delete_cv(cv, info.changed_at).unwrap();
    assert!(matches!(
        store.cv_answers(cv),
        Err(StoreError::NotFound("CV"))
    ));
}

#[test]
fn several_changes_at_once_all_happen_or_none_does() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("jobhelm.db");
    let mut store = Store::open(&path).unwrap();
    let acme = draft("Acme", "Nurse", Stage::Saved);
    let add = |store: &mut Store| store.add_application(&acme, days_ago(1)).map(drop);

    let failed: Result<(), StoreError> = store.at_once(|store| {
        store.put("a", &1)?;
        add(store)?;
        Err(StoreError::NotFound("job"))
    });
    assert!(failed.is_err());
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        store.at_once(|store| -> Result<(), StoreError> {
            add(store)?;
            panic!("halfway");
        })
    }));
    assert!(crashed.is_err());
    assert_eq!(store.get::<i32>("a").unwrap(), None);
    assert_eq!(store.applications().unwrap(), vec![]);

    // A part that fails takes back only itself, when the whole goes on.
    let done: Result<(), StoreError> = store.at_once(|store| {
        add(store)?;
        let part: Result<(), StoreError> = store.at_once(|store| {
            store.put("a", &1)?;
            Err(StoreError::NotFound("job"))
        });
        assert!(part.is_err());
        store.put("b", &2)
    });
    done.unwrap();
    let other = Store::open(&path).unwrap();
    assert_eq!(other.applications().unwrap().len(), 1);
    assert_eq!(other.get::<i32>("a").unwrap(), None);
    assert_eq!(other.get::<i32>("b").unwrap(), Some(2));
}

#[test]
fn two_copies_of_the_program_do_not_overwrite_each_other() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("jobhelm.db");
    Store::open(&path).unwrap().put("count", &0).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                let mut store = Store::open(&path).unwrap();
                for _ in 0..50 {
                    let counted: Result<(), StoreError> = store.at_once(|store| {
                        let count: i32 = store.get("count")?.unwrap();
                        store.put("count", &(count + 1))
                    });
                    counted.unwrap();
                }
            });
        }
    });
    let store = Store::open(&path).unwrap();
    assert_eq!(store.get::<i32>("count").unwrap(), Some(100));
}

#[test]
fn different_applications_are_not_taken_for_copies() {
    let with = |company: &str, role: &str, url: &str, on: i32| {
        let mut new = draft(company, role, Stage::Applied);
        new.url = url.into();
        new.applied_on = Some(day(on));
        new
    };
    let store = Store::in_memory().unwrap();
    let general = "https://jobs.example/all";
    for rows in [
        vec![
            with("Acme", "Nurse", general, 9),
            with("Beta", "Cook", general, 9),
            with("Gamma", "Driver", general, 9),
        ],
        vec![
            with("Acme", "Nurse", "https://acme.example/1", 9),
            with("Acme", "Nurse", "https://acme.example/2", 1),
        ],
        vec![
            with("Acme", "C++ Developer", "", 9),
            with("Acme", "C# Developer", "", 9),
            with("Acme", "C Developer", "", 9),
        ],
        vec![
            with("\u{2713}", "Nurse", "", 9),
            with("\u{2717}", "Nurse", "", 9),
        ],
    ] {
        let copies = store
            .duplicates(&items(&rows).iter().collect::<Vec<_>>())
            .unwrap();
        assert!(copies.iter().all(Option::is_none), "{rows:?}");
    }
}

#[test]
fn a_copy_is_added_when_the_user_wants_it() {
    let mut store = Store::in_memory().unwrap();
    let nurse = draft("Acme", "Nurse", Stage::Applied);
    let mut rows = items(&[nurse.clone(), nurse]);
    rows[1].anyway = true;
    let done = store.import("a.csv", &rows, days_ago(1)).unwrap();
    assert_eq!((done.added, done.duplicates), (2, 0));
}

#[test]
fn closed_applications_from_a_file_do_not_claim_that_there_was_no_interview() {
    let mut store = Store::in_memory().unwrap();
    let mut rows = Vec::new();
    for number in 0..14 {
        let mut new = draft("Acme", &format!("{number}"), Stage::Rejected);
        new.applied_on = Some(day(40));
        new.found_through = Some(FoundThrough::Referral);
        rows.push(new);
    }
    let mut rows = items(&rows);
    for row in rows.iter_mut().take(12) {
        row.before = Some(Stage::Interview);
    }
    store.import("a.csv", &rows, days_ago(1)).unwrap();
    let overview = store.overview(today()).unwrap();
    assert_eq!(overview.rates.interview, Some(1.0));
    assert_eq!(
        (overview.rates.response, overview.rates.left_out),
        (Some(1.0), 2)
    );
    let referral = overview.sources.counts[0];
    assert_eq!((referral.applications, referral.interviews), (12, Some(12)));
    assert_eq!(overview.sources.left_out, 2);

    let all = store.applications().unwrap();
    let told = all.iter().find(|each| each.draft.role == "0").unwrap();
    let path: Vec<_> = store
        .history(told.id)
        .unwrap()
        .iter()
        .map(|change| (change.from, change.to))
        .collect();
    assert_eq!(
        path,
        [
            (None, Stage::Interview),
            (Some(Stage::Interview), Stage::Rejected)
        ]
    );
    // Undoing the import leaves no trace in the numbers.
    let id = store.last_import().unwrap().unwrap().id;
    store.undo_import(id).unwrap();
    let after = store.overview(today()).unwrap();
    assert_eq!((after.rates.interview, after.rates.left_out), (None, 0));
    assert_eq!(after.sources.counts, []);
}

#[test]
fn a_withdrawn_application_from_a_file_is_not_one_without_an_answer() {
    let mut store = Store::in_memory().unwrap();
    let row = |role: &str, stage| {
        let mut new = draft("Acme", role, stage);
        new.applied_on = Some(day(40));
        new
    };
    let rows = [
        row("Nurse", Stage::Rejected),
        row("Cook", Stage::Applied),
        row("Driver", Stage::Withdrawn),
    ];
    store.import("a.csv", &items(&rows), days_ago(1)).unwrap();
    let rates = store.overview(today()).unwrap().rates;
    assert_eq!(rates.response, Some(0.5));
}

#[test]
fn an_old_undo_never_reaches_a_newer_import() {
    let mut store = Store::in_memory().unwrap();
    let rows = items(&[draft("Acme", "Nurse", Stage::Applied)]);
    let first = store
        .import("a.csv", &rows, days_ago(2))
        .unwrap()
        .id
        .unwrap();
    store.undo_import(first).unwrap();
    store.import("b.csv", &rows, days_ago(1)).unwrap();
    assert!(matches!(
        store.undo_import(first),
        Err(StoreError::NotFound(_))
    ));
    assert_eq!(store.applications().unwrap().len(), 1);

    let gone = store.add_cv("Ward", "", &"x", days_ago(2)).unwrap();
    store.delete_cv(gone.id, gone.changed_at).unwrap();
    assert_ne!(
        store.add_cv("Ward", "", &"x", days_ago(1)).unwrap().id,
        gone.id
    );
    let person = PersonDraft {
        name: "Omar".into(),
        ..PersonDraft::default()
    };
    let gone = store.add_person(&person, days_ago(2)).unwrap();
    store.delete_person(gone.id, gone.updated_at).unwrap();
    assert_ne!(store.add_person(&person, days_ago(1)).unwrap().id, gone.id);
}

#[test]
fn a_referral_counts_as_a_change_and_says_whether_a_reminder_comes() {
    let mut store = Store::in_memory().unwrap();
    let omar = PersonDraft {
        name: "Omar".into(),
        ..PersonDraft::default()
    };
    let person = store.add_person(&omar, days_ago(9)).unwrap();
    let sent = draft("Acme", "Nurse", Stage::Applied);
    let application = store.add_application(&sent, days_ago(9)).unwrap();
    let now = Timestamp::now()
        .to_zoned_datetime(TimeZone::system())
        .date();
    let asked = |store: &mut Store, days: i32| {
        let on = now.checked_sub(days.days()).unwrap();
        let person = store
            .set_asked(person.id, application.id, Some(on), Timestamp::now())
            .unwrap();
        person.links[0].reminder_on
    };
    assert_eq!(asked(&mut store, 0), now.checked_add(7.days()).ok());
    assert_eq!(asked(&mut store, 60), None, "too long ago");

    // A page from before that removes neither of them.
    assert!(matches!(
        store.delete_person(person.id, person.updated_at),
        Err(StoreError::Conflict(_))
    ));
    assert!(matches!(
        store.delete_application(application.id, application.updated_at),
        Err(StoreError::Conflict(_))
    ));
    let mut moved = sent;
    moved.stage = Stage::Interview;
    change(&mut store, application.id, &moved, Timestamp::now()).unwrap();
    assert_eq!(asked(&mut store, 0), None, "it has moved on");
}

#[test]
fn a_cv_that_cannot_be_read_is_not_thrown_away() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("jobhelm.db");
    std::fs::copy("tests/fixtures/first-release.db", &path).unwrap();
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute(
        "UPDATE settings SET value = '{\"text\": \"Sam' WHERE key = 'cv'",
        [],
    )
    .unwrap();
    drop(old);
    let store = Store::open(&path).unwrap();
    assert_eq!(store.cvs().unwrap(), []);
    drop(store);
    let kept: String = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row("SELECT value FROM settings WHERE key = 'cv'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert!(kept.contains("Sam"));
}

#[test]
fn adding_a_job_again_keeps_what_is_left_out() {
    let mut store = Store::in_memory().unwrap();
    let mine = Posting {
        source: "added".into(),
        location: "Leeds".into(),
        ..posting("1", "Cashier")
    };
    store.add_job(&mine, days_ago(3)).unwrap();
    let other = Posting {
        description: "Another text".into(),
        location: String::new(),
        ..mine.clone()
    };
    let (job, _) = store.add_job(&other, days_ago(2)).unwrap();
    assert_eq!(job.posting.description, "Another text");
    assert_eq!(job.posting.location, "Leeds");

    let named = |id: &str| Posting {
        external_id: id.into(),
        ..mine.clone()
    };
    for id in ["1 2", "12", "2"] {
        store.add_job(&named(id), days_ago(1)).unwrap();
    }
    let found = store.jobs_named("added", "1").unwrap();
    let ids: Vec<_> = found.iter().map(|job| &job.posting.external_id).collect();
    assert_eq!(ids, ["1", "1 2"]);
}

#[test]
fn a_search_reads_commas_as_people_mean_them() {
    let mut store = Store::in_memory().unwrap();
    let nurse = Posting {
        location: "Bristol".into(),
        ..posting("1", "Nurse")
    };
    store
        .record_board(BOARD, &[nurse], true, days_ago(1))
        .unwrap();
    let search = |text: &str| {
        store.jobs(&JobQuery {
            text: text.into(),
            ..JobQuery::default()
        })
    };
    for text in ["nurse, Bristol", "nurse,bristol", " , nurse ,"] {
        assert_eq!(search(text).unwrap().total, 1, "{text}");
    }
    let much = search(&"word ".repeat(2_000));
    assert!(matches!(much, Err(StoreError::Invalid(_))));
}

#[test]
fn jobs_without_a_stated_level_are_counted_and_come_after_the_others() {
    let mut store = Store::in_memory().unwrap();
    let at = |id: &str, location: &str, level: Option<Level>| Posting {
        location: location.into(),
        workplace: None,
        level,
        ..posting(id, id)
    };
    let all = [
        at("a", "Leeds", Some(Level::Entry)),
        at("b", "Leeds", None),
        at("c", "Leeds", Some(Level::Senior)),
        at("d", "", Some(Level::Entry)),
        at("e", "", None),
        at("f", "Paris", None),
    ];
    store.record_board(BOARD, &all, true, days_ago(1)).unwrap();
    let query = |levels: &[Level], unstated_level: bool, place: bool| JobQuery {
        levels: levels.to_vec(),
        unstated_level,
        locations: place.then(|| Locations {
            sure: vec![("Leeds".into(), None)],
            unclear: vec![(String::new(), None)],
            elsewhere: vec![("Paris".into(), None)],
        }),
        ..JobQuery::default()
    };
    let asked = |query: &JobQuery| {
        let page = store.jobs(query).unwrap();
        let counts = (page.total, page.unclear, page.unstated_level);
        (titles(&store, query), counts)
    };
    let list = |titles: &[&str]| {
        titles
            .iter()
            .map(|title| (*title).to_owned())
            .collect::<Vec<_>>()
    };
    let entry = [Level::Entry];
    assert_eq!(
        asked(&query(&entry, false, true)),
        (list(&["a", "d"]), (2, 1, 2))
    );
    assert_eq!(
        asked(&query(&entry, true, true)),
        (list(&["a", "b", "d", "e"]), (4, 2, 2))
    );
    assert_eq!(asked(&query(&entry, false, false)).1, (2, 0, 3));
    assert_eq!(
        asked(&query(&[], true, true)),
        (list(&["b", "e"]), (2, 1, 2))
    );
    assert_eq!(asked(&query(&[], false, true)).1, (5, 2, 0));
    // Those somewhere else are counted, and come last when they are asked for.
    let elsewhere = |levels: &[Level], unstated: bool, elsewhere: bool| JobQuery {
        elsewhere,
        ..query(levels, unstated, true)
    };
    let counted = |query: &JobQuery| {
        let page = store.jobs(query).unwrap();
        (titles(&store, query), page.total, page.elsewhere)
    };
    assert_eq!(counted(&elsewhere(&entry, false, false)).2, 0);
    assert_eq!(counted(&elsewhere(&entry, true, false)).1, 4);
    assert_eq!(counted(&elsewhere(&entry, true, false)).2, 1);
    assert_eq!(
        counted(&elsewhere(&entry, true, true)),
        (list(&["a", "b", "d", "e", "f"]), 5, 1)
    );
    assert_eq!(counted(&query(&[], false, false)).2, 0);
    // Pages go on where the one before ended, from part to part.
    let mut seen = Vec::new();
    for offset in 0..5 {
        let page = JobQuery {
            limit: 1,
            offset,
            ..query(&entry, true, true)
        };
        seen.extend(titles(&store, &page));
    }
    assert_eq!(seen, ["a", "b", "d", "e"]);
}

#[test]
fn an_application_id_is_never_used_again() {
    let mut store = Store::in_memory().unwrap();
    let acme = draft("Acme", "Nurse", Stage::Applied);
    let gone = store.add_application(&acme, days_ago(2)).unwrap();
    store
        .queue_replies(&[mail("Acme", "No", Signal::Rejection)], days_ago(1))
        .unwrap();
    let message = store.suggestions().unwrap()[0].id;
    store.delete_application(gone.id, gone.updated_at).unwrap();
    let globex = draft("Globex", "Cook", Stage::Applied);
    store.add_application(&globex, days_ago(1)).unwrap();
    // A page from before the change still shows Acme.
    let approve = Decision::Approve {
        application_id: gone.id,
        stage: Stage::Rejected,
    };
    assert!(matches!(
        store.decide(message, approve, days_ago(0)),
        Err(StoreError::NotFound(_))
    ));
    assert_eq!(store.applications().unwrap()[0].draft.stage, Stage::Applied);
}

/// A message from a company.
fn mail(company: &str, subject: &str, signal: Signal) -> Reply {
    Reply {
        message_id: format!("<{subject}@{company}>"),
        account: "sam@mail.example".into(),
        from_name: company.into(),
        from_address: format!("jobs@{}.example", company.to_lowercase()),
        subject: subject.into(),
        snippet: String::new(),
        received_at: days_ago(1),
        signal,
    }
}

#[test]
fn a_message_from_the_employer_is_news() {
    let mut store = Store::in_memory().unwrap();
    let mut sent = draft("Acme", "Nurse", Stage::Applied);
    sent.applied_on = Some(day(20));
    store.add_application(&sent, days_ago(20)).unwrap();
    let stale = |store: &Store| store.overview(today()).unwrap().stale.len();
    assert_eq!(stale(&store), 1);
    store
        .queue_replies(
            &[mail("Acme", "Your documents", Signal::Other)],
            days_ago(1),
        )
        .unwrap();
    assert_eq!(stale(&store), 0, "it waits in the inbox");
    let message = store.suggestions().unwrap()[0].id;
    store
        .decide(message, Decision::Dismiss, days_ago(0))
        .unwrap();
    assert_eq!(stale(&store), 0, "the user has read it");

    // An old message that is approved today is old news.
    let mut store = Store::in_memory().unwrap();
    let id = store.add_application(&sent, days_ago(40)).unwrap().id;
    let old = Reply {
        received_at: days_ago(18),
        ..mail("Acme", "Interview", Signal::Interview)
    };
    store.queue_replies(&[old], days_ago(0)).unwrap();
    let message = store.suggestions().unwrap()[0].id;
    let approve = Decision::Approve {
        application_id: id,
        stage: Stage::Interview,
    };
    store.decide(message, approve, days_ago(0)).unwrap();
    assert_eq!(store.overview(today()).unwrap().stale[0].quiet_days, 18);
}

#[test]
fn a_message_about_a_saved_job_says_when_it_was_sent_at_the_latest() {
    for signal in [Signal::Interview, Signal::Rejection] {
        let mut store = Store::in_memory().unwrap();
        let saved = draft("Acme", "Nurse", Stage::Saved);
        let id = store.add_application(&saved, days_ago(30)).unwrap().id;
        let old = Reply {
            received_at: days_ago(25),
            ..mail("Acme", "News", signal)
        };
        store.queue_replies(&[old], days_ago(0)).unwrap();
        let suggestion = store.suggestions().unwrap().remove(0);
        let approve = Decision::Approve {
            application_id: id,
            stage: suggestion.proposed_stage.unwrap(),
        };
        store.decide(suggestion.id, approve, days_ago(0)).unwrap();
        let sent = store.applications().unwrap()[0].draft.applied_on;
        let then = days_ago(25).to_zoned_datetime(TimeZone::system()).date();
        assert_eq!(sent, Some(then));
        assert_eq!(
            store
                .overview(today())
                .unwrap()
                .weeks
                .last()
                .unwrap()
                .applied,
            0
        );
    }
}

#[test]
fn a_very_short_company_name_does_not_claim_the_mail_of_others() {
    // The ids, in the order of adding them below.
    let id = |company: &str| Some(if company == "On" { 1 } else { 2 });
    let about = |from: &str, address: &str, subject: &str| {
        let mut store = Store::in_memory().unwrap();
        for company in ["On", "Acme"] {
            let sent = draft(company, "Nurse", Stage::Applied);
            store.add_application(&sent, days_ago(3)).unwrap();
        }
        let message = Reply {
            from_name: from.into(),
            from_address: address.into(),
            ..mail("x", subject, Signal::Rejection)
        };
        store.queue_replies(&[message], days_ago(1)).unwrap();
        store.suggestions().unwrap()[0].application_id
    };
    for subject in [
        "Update on your application",
        "Update on your application to Acme",
    ] {
        assert_eq!(
            about("Jane Doe", "jobs@acme.com", subject),
            id("Acme"),
            "{subject}"
        );
    }
    assert_eq!(about("Jane Doe", "jobs@on.com", "News"), id("On"));
}
