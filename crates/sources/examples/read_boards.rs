//! Reads live boards through the real client, to check adapters, the catalog,
//! and samples of the employer directory.
//!
//! ```sh
//! cargo run -p jobhelm-sources --example read_boards -- https://boards.greenhouse.io/khanacademy
//! cargo run -p jobhelm-sources --example read_boards -- catalog
//! cargo run -p jobhelm-sources --example read_boards -- pace 5 greenhouse:khanacademy lever:ro
//! ```
//!
//! `pace` waits that many seconds between boards. This makes real requests, so
//! run it by hand and seldom.

use std::collections::{HashMap, HashSet};
use std::process::ExitCode;
use std::time::Duration;

use jobhelm_sources::{Board, BoardRead, Client, CountryCode, SourceError, catalog, place_of};

#[tokio::main]
async fn main() -> Result<ExitCode, SourceError> {
    let mut boards: Vec<(String, Board)> = Vec::new();
    let mut pace = Duration::from_millis(200);
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "pace" {
            pace = arguments
                .next()
                .and_then(|seconds| seconds.parse().ok())
                .map_or(pace, Duration::from_secs);
        } else if argument == "catalog" {
            boards.extend(
                catalog()
                    .iter()
                    .map(|e| (e.company.to_owned(), e.board.clone())),
            );
        } else if let Some(board) = Board::from_url(&argument) {
            boards.push((String::new(), board));
        } else {
            eprintln!("not a board JobHelm can read: {argument}");
            return Ok(ExitCode::from(2));
        }
    }
    let client = Client::new()?;
    let mut reads = Vec::new();
    for (company, board) in boards {
        let client = client.clone();
        reads.push(tokio::spawn(async move {
            let named = (!company.is_empty()).then_some(company.as_str());
            let read = client.read(&board, named).await;
            report(&board, &read)
        }));
        tokio::time::sleep(pace).await;
    }
    let mut failed = 0;
    for read in reads {
        failed += usize::from(!read.await.unwrap_or(false));
    }
    println!("{failed} failed");
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Prints one line for a board. False when it failed, is empty, or is partly read.
fn report(board: &Board, read: &Result<BoardRead, SourceError>) -> bool {
    let read = match read {
        Ok(read) => read,
        Err(error) => {
            println!("FAIL\t{board}\t0\t\t\t{error}");
            return false;
        }
    };
    let jobs = &read.postings;
    let good = !jobs.is_empty() && (read.complete || board.is_feed());
    let mut countries: HashMap<CountryCode, usize> = HashMap::new();
    for job in jobs {
        // Places named for certain, not the many countries of an area.
        let spots = place_of(&job.location).spots;
        let named: HashSet<CountryCode> = spots
            .iter()
            .filter(|spot| spot.certain)
            .map(|spot| spot.country)
            .collect();
        for country in named {
            *countries.entry(country).or_default() += 1;
        }
    }
    let mut countries: Vec<_> = countries.into_iter().collect();
    countries.sort_by_key(|(code, count)| (usize::MAX - count, *code));
    let countries: Vec<String> = countries
        .iter()
        .take(12)
        .map(|(code, count)| format!("{code}:{count}"))
        .collect();
    let titles: Vec<&str> = jobs
        .iter()
        .step_by((jobs.len() / 5).max(1))
        .take(5)
        .map(|job| job.title.as_str())
        .collect();
    println!(
        "{}\t{board}\t{}\t{}\t{}\t{}",
        if good {
            "ok"
        } else if jobs.is_empty() {
            "empty"
        } else {
            "partly"
        },
        jobs.len(),
        jobs.first().map_or("", |job| job.company.as_str()),
        countries.join(", "),
        titles.join(" / "),
    );
    good
}
