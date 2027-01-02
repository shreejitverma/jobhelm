//! Fills an empty data folder with 10,000 invented jobs and 500 applications,
//! to measure JobHelm the way `docs/QUALITY.md` asks. `scripts/measure.py`
//! uses it.
//!
//! ```sh
//! cargo run --release -p jobhelm-core --example seed -- /tmp/measure
//! ```

use std::{error::Error, fs, path::Path};

use jiff::{Timestamp, ToSpan, ZonedDateTime};
use jobhelm_core::{
    ApplicationDraft, FoundThrough, Level, PersonDraft, Posting, Reply, Signal, Stage, Store,
    Workplace,
};

const JOBS: u16 = 10_000;
const JOBS_ON_A_BOARD: usize = 50;
const APPLICATIONS: u16 = 500;
const PEOPLE: u16 = 200;
const REPLIES: u16 = 300;

const ROLES: &[&str] = &[
    "Registered Nurse",
    "Line Cook",
    "Data Analyst",
    "Electrician",
    "Primary School Teacher",
    "Warehouse Operative",
    "Senior Software Engineer",
    "Payroll Manager",
    "Graduate Accountant",
    "Delivery Driver",
    "Marketing Lead",
    "Care Assistant",
    "Hotel Receptionist",
    "Site Manager",
    "Dental Hygienist",
    "Customer Support Agent",
    "Paralegal",
    "Welder",
    "Graphic Designer",
];
const PLACES: &[&str] = &[
    "Berlin, Germany",
    "Leeds, United Kingdom",
    "Austin, TX",
    "Toronto, Canada",
    "Remote",
    "Paris, France",
    "Bengaluru, India",
    "Dublin, Ireland",
    "Remote - Europe",
    "Madrid, Spain",
    "London",
    "New York, NY or Remote",
    "Sydney, Australia",
    "Multiple locations",
    "Osaka, Japan",
    "Lisbon, Portugal",
    "Chicago, Illinois",
    "Warsaw, Poland",
    "Headquarters",
    "Lagos, Nigeria",
];
const SENTENCES: &[&str] = &[
    "You will work with a small team that looks after people every day.",
    "We need someone who plans ahead and keeps clear records.",
    "Requirements: experience with Excel, scheduling, and customer service.",
    "You keep the workplace safe and report problems early.",
    "We offer training, paid leave, and regular hours.",
    "Experience with SQL, Python, or a similar tool helps but is not needed.",
    "You will speak with customers by phone and in person.",
    "Our shifts are planned four weeks ahead, and you can swap them.",
];

fn main() -> Result<(), Box<dyn Error>> {
    let folder = std::env::args().nth(1).ok_or("Name an empty folder.")?;
    let folder = Path::new(&folder);
    fs::create_dir_all(folder)?;
    let file = folder.join("jobhelm.db");
    if file.exists() {
        return Err("That folder already has data.".into());
    }
    let mut store = Store::open(&file)?;
    let now = Timestamp::now();
    jobs(&mut store, now)?;
    applications(&mut store, now)?;
    people(&mut store, now)?;
    replies(&mut store, now)?;
    store.tidy_up()?;
    Ok(())
}

/// One of a list, over and over.
fn pick<T: Copy>(from: &[T], number: u16) -> T {
    from[usize::from(number) % from.len()]
}

fn company(number: u16) -> String {
    format!(
        "{} {number}",
        pick(
            &["Harbour", "Maple", "Copper", "Juniper", "Northway"],
            number
        )
    )
}

fn jobs(store: &mut Store, now: Timestamp) -> Result<(), Box<dyn Error>> {
    let numbers: Vec<u16> = (0..JOBS).collect();
    let today = ZonedDateTime::now().date();
    for (board, numbers) in (0..).zip(numbers.chunks(JOBS_ON_A_BOARD)) {
        let source = format!("greenhouse:board{board}");
        let postings: Vec<Posting> = numbers
            .iter()
            .map(|&n| {
                let (rank, level) = pick(
                    &[
                        ("", None),
                        ("Senior ", Some(Level::Senior)),
                        ("Junior ", Some(Level::Entry)),
                    ],
                    n,
                );
                Posting {
                    source: source.clone(),
                    external_id: n.to_string(),
                    company: company(board),
                    title: format!("{rank}{} {}", pick(ROLES, n), n % 7),
                    url: format!("https://boards.example.com/{board}/{n}"),
                    location: pick(PLACES, n % 1000 * 7 + board).into(),
                    workplace: pick(&[None, Some(Workplace::Remote), Some(Workplace::OnSite)], n),
                    level,
                    posted_on: (n % 4 != 0).then(|| today.saturating_sub(i64::from(n % 90).days())),
                    // About 4,000 letters, as real postings have.
                    description: (0..64)
                        .map(|i| pick(SENTENCES, n + i * 3))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    pay: (n % 5 == 0).then(|| "USD 50,000 to 60,000 a year".into()),
                }
            })
            .collect();
        store.record_board(&source, &postings, true, now)?;
    }
    Ok(())
}

fn applications(store: &mut Store, now: Timestamp) -> Result<(), Box<dyn Error>> {
    let stages = [
        Stage::Applied,
        Stage::Rejected,
        Stage::Interview,
        Stage::Saved,
        Stage::Applied,
        Stage::Offer,
    ];
    let ways = [
        None,
        Some(FoundThrough::JobBoard),
        Some(FoundThrough::Referral),
    ];
    let today = ZonedDateTime::now().date();
    for n in 0..APPLICATIONS {
        let stage = pick(&stages, n);
        let days = i64::from(n % 120);
        let draft = ApplicationDraft {
            job_id: (n % 2 == 0).then_some(i64::from(n) * 20 + 1),
            company: company(n % 200),
            role: pick(ROLES, n).into(),
            url: String::new(),
            stage,
            applied_on: (stage != Stage::Saved).then(|| today.saturating_sub(days.days())),
            next_action: if n % 10 == 0 {
                "Call them".into()
            } else {
                String::new()
            },
            next_action_on: (n % 10 == 0).then_some(today),
            notes: "They were kind on the phone. ".repeat(5),
            found_through: pick(&ways, n),
            worked_there_before: false,
            cv_id: None,
        };
        store.add_application(&draft, now - (days * 24).hours())?;
    }
    Ok(())
}

fn people(store: &mut Store, now: Timestamp) -> Result<(), Box<dyn Error>> {
    for n in 0..PEOPLE {
        let person = PersonDraft {
            name: format!("Person {n}"),
            company: company(n),
            role: "Team lead".into(),
            known_from: "School".into(),
            contact: format!("person{n}@example.com"),
            notes: String::new(),
        };
        let person = store.add_person(&person, now)?;
        store.link_person(person.id, i64::from(n) + 1, now)?;
    }
    Ok(())
}

fn replies(store: &mut Store, now: Timestamp) -> Result<(), Box<dyn Error>> {
    let replies: Vec<Reply> = (0..REPLIES)
        .map(|n| Reply {
            message_id: format!("<{n}@example.com>"),
            account: "robin@example.com".into(),
            from_name: format!("{} Careers", company(n % 200)),
            from_address: format!("jobs{n}@example.com"),
            subject: format!("Your application to {}", company(n % 200)),
            snippet: "Thank you for applying. We would like to meet you.".into(),
            received_at: now,
            signal: Signal::Interview,
        })
        .collect();
    store.queue_replies(&replies, now)?;
    Ok(())
}
