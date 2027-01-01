//! Reads live boards through the real client, to check adapters and the catalog.
//!
//! ```sh
//! cargo run -p jobhelm-sources --example read_boards -- https://boards.greenhouse.io/khanacademy
//! cargo run -p jobhelm-sources --example read_boards -- catalog
//! ```
//!
//! This makes real requests, so run it by hand and seldom.

use std::process::ExitCode;

use jobhelm_sources::{Board, BoardRead, Client, SourceError, catalog};

type Read = (String, Board, Result<BoardRead, SourceError>);

#[tokio::main]
async fn main() -> Result<ExitCode, SourceError> {
    let mut boards: Vec<(String, Board)> = Vec::new();
    for argument in std::env::args().skip(1) {
        if argument == "catalog" {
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
    let reads: Vec<_> = boards
        .into_iter()
        .map(|(company, board)| {
            let client = client.clone();
            tokio::spawn(async move {
                let named = (!company.is_empty()).then_some(company.as_str());
                let read = client.read(&board, named).await;
                (company, board, read)
            })
        })
        .collect();
    let mut failed = 0;
    for read in reads {
        let Ok(read) = read.await else {
            failed += 1;
            continue;
        };
        failed += usize::from(!report(&read));
    }
    println!("{failed} failed");
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Prints one line for a board. False when it failed, is empty, or is partly read.
fn report((company, board, read): &Read) -> bool {
    let read = match read {
        Ok(read) => read,
        Err(error) => {
            println!("FAIL  {board}: {error}");
            return false;
        }
    };
    let jobs = &read.postings;
    let share = |test: &dyn Fn(&jobhelm_core::Posting) -> bool| {
        jobs.iter().filter(|job| test(job)).count() * 100 / jobs.len().max(1)
    };
    let good = !jobs.is_empty() && (read.complete || board.is_feed());
    println!(
        "{}  {board}: {} jobs, described {}%, dated {}%, placed {}%, levelled {}%, naming \"{}\" {}%; {}",
        if good { "ok  " } else { "FAIL" },
        jobs.len(),
        share(&|job| !job.description.is_empty()),
        share(&|job| job.posted_on.is_some()),
        share(&|job| !job.location.is_empty()),
        share(&|job| job.level.is_some()),
        company,
        share(&|job| job.description.contains(company.as_str())),
        jobs.first().map_or("", |job| job.title.as_str()),
    );
    good
}
