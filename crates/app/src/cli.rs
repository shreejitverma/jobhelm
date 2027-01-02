//! The command line.

use std::{
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use clap::{Parser, Subcommand};
use jiff::{Timestamp, tz::TimeZone};
use jobhelm_core::{Store, StoreError};
use jobhelm_cv::{CvReview, CvText};
use tokio::{net::TcpListener, task::JoinHandle};

use crate::{
    App, Kind, Problem, boards,
    cv::{self, JobChoice},
    data, export, jobs, mail,
    secrets::Secrets,
    server::{self, AssetSource},
    services::Services,
    shortcut::{self, Folders, Target},
    state::{blocking, folder_code},
};

const DATABASE: &str = "jobhelm.db";
const DEFAULT_PORT: u16 = 4627;
/// How long requests that are still running may hold up the end.
const LAST_REQUESTS: Duration = Duration::from_secs(5);

/// Your whole job search in one free, private app.
///
/// Without a command, JobHelm starts and opens in your browser.
#[derive(Debug, Parser)]
#[command(name = "jobhelm", version)]
pub struct Cli {
    /// Keep the data in this folder instead of the usual one.
    #[arg(long, global = true, env = "JOBHELM_DATA_DIR", value_name = "FOLDER")]
    pub data_dir: Option<PathBuf>,
    /// The port to use on this computer.
    #[arg(long, default_value_t = DEFAULT_PORT)]
    pub port: u16,
    /// Do not open the browser.
    #[arg(long)]
    pub no_open: bool,
    /// Start on its own and return at once. The shortcut uses this.
    #[arg(long, hide = true)]
    pub background: bool,
    /// Show problems in a window, because there is no terminal.
    #[arg(long, hide = true)]
    pub in_background: bool,
    /// What to do.
    #[command(subcommand)]
    pub command: Option<Command>,
}

impl Cli {
    /// This program with the options that decide which JobHelm it opens.
    fn target(&self) -> io::Result<Target> {
        let mut options = Vec::new();
        if let Some(folder) = &self.data_dir {
            options.push("--data-dir".to_owned());
            options.push(std::path::absolute(folder)?.display().to_string());
        }
        if self.port != DEFAULT_PORT {
            options.push("--port".to_owned());
            options.push(self.port.to_string());
        }
        Ok(Target {
            program: std::env::current_exe()?,
            options,
        })
    }
}

/// What JobHelm can do without the browser.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Read all your job boards.
    Refresh,
    /// Look for replies from employers.
    Mail {
        /// What to do with mail.
        #[command(subcommand)]
        command: MailCommand,
    },
    /// Check a CV.
    Cv {
        /// What to do with a CV.
        #[command(subcommand)]
        command: CvCommand,
    },
    /// Show your applications.
    List,
    /// Print your applications as CSV, for a spreadsheet.
    Export,
    /// Save a copy of all your data to a new file.
    Backup {
        /// The file to create.
        file: PathBuf,
    },
    /// Go back to a backup. Your current data is kept in a dated file. Close JobHelm first.
    Restore {
        /// A file made with "backup".
        file: PathBuf,
    },
    /// Add JobHelm to your apps, so you can open it without a terminal.
    Shortcut {
        /// Take it away again.
        #[arg(long)]
        remove: bool,
    },
    /// Show where your data is kept.
    Where,
    /// Show the licenses and credits of what JobHelm is made from.
    Licenses,
}

/// What JobHelm can do with mail.
#[derive(Debug, Subcommand)]
pub enum MailCommand {
    /// Look for new replies in every mail account.
    Sync,
}

/// What JobHelm can do with a CV.
#[derive(Debug, Subcommand)]
pub enum CvCommand {
    /// Check a CV file, and compare it with a job if you like.
    Check {
        /// The CV: a PDF, Word, Markdown, or text file.
        file: PathBuf,
        /// The job: a link to it, or a file with its description.
        #[arg(long, value_name = "LINK_OR_FILE")]
        job: Option<String>,
    },
}

/// Finds the password store for a data folder.
pub type SecretsFor = Box<dyn Fn(&Path) -> io::Result<Arc<dyn Secrets>>>;

/// What the program needs from outside itself.
pub struct Parts {
    /// Job boards, mail, and AI.
    pub services: Arc<dyn Services>,
    /// The password store for a data folder, which exists by then.
    pub secrets: SecretsFor,
    /// The web app.
    pub assets: AssetSource,
    /// Opens an address in the browser.
    pub open_browser: fn(&str) -> io::Result<()>,
    /// Shows a problem in a window, and returns when it was read.
    pub show_problem: fn(&str),
}

/// Does what the command line asks for. Results go to `out`.
pub async fn run(cli: Cli, parts: Parts, out: &mut dyn Write) -> Result<ExitCode, Problem> {
    let itself = |error: io::Error| internal("JobHelm could not start", &error);
    let folder = data_folder(cli.data_dir.as_deref())?;
    let target = cli.target().map_err(itself)?;
    match cli.command {
        Some(Command::Where) => print(out, &format!("{}\n", folder.join(DATABASE).display()))?,
        Some(Command::Licenses) => print(out, &crate::licenses())?,
        Some(Command::Shortcut { remove }) => {
            let user = directories::BaseDirs::new().ok_or_else(no_home)?;
            let folders = Folders {
                home: user.home_dir().to_owned(),
                data: user.data_dir().to_owned(),
                local: user.data_local_dir().to_owned(),
            };
            let done = if remove {
                shortcut::remove(&folders)?
            } else {
                shortcut::create(&target, &folders)?
            };
            print(out, &format!("{done}\n"))?;
        }
        None if cli.background => shortcut::start_in_background(&target).map_err(itself)?,
        None => start(cli, &folder, &target, parts, out).await?,
        Some(command) => {
            let open = match command {
                Command::Restore { .. } => Store::open_to_restore,
                _ => Store::open,
            };
            let app = open_app(&folder, parts.services, &parts.secrets, open, &target)?;
            return perform(command, &app, out).await;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Starts the server and opens the browser. When JobHelm is running already,
/// only the browser is opened.
async fn start(
    cli: Cli,
    folder: &Path,
    target: &Target,
    parts: Parts,
    out: &mut dyn Write,
) -> Result<(), Problem> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, cli.port));
    let listener = match TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) => {
            let url = running_copy(address, folder, &error).await?;
            print(out, &format!("JobHelm is already running at {url}\n"))?;
            if let Some(shown) = show(out, &url, &cli, &parts)? {
                let _ = shown.await;
            }
            return Ok(());
        }
    };
    let services = Arc::clone(&parts.services);
    let app = open_app(folder, services, &parts.secrets, Store::open, target)?;
    let url = address_of(&listener)?;
    print(out, &format!("JobHelm is running at {url}\n"))?;
    print(
        out,
        "Keep this window open. Press Ctrl+C to stop, or choose Quit in Settings.\n",
    )?;
    // JobHelm goes on while the window with a problem is open.
    drop(show(out, &url, &cli, &parts)?);
    // Unpacking the list of employers takes a moment. Do it before someone waits.
    tokio::task::spawn_blocking(|| jobhelm_sources::search_directory("a", 1));
    let stop = Arc::new(AtomicBool::new(false));
    let (renewed, stopped) = (app.clone(), Arc::clone(&stop));
    // When this fails, the next start tries again. Until then the levels are those
    // of the rule before.
    let renewing = tokio::spawn(async move { jobs::renew_levels(&renewed, &stopped).await });
    let router = server::router(app.clone(), parts.assets);
    let serving = server::serve(listener, router, app.clone());
    let give_up = async {
        app.until_quit().await;
        tokio::time::sleep(LAST_REQUESTS).await;
    };
    // A backup that is being brought back may have nobody waiting for the answer.
    let ending = async {
        let served = tokio::select! {
            result = serving => result,
            () = give_up => Ok(()),
        };
        app.until_restored().await;
        served
    };
    // Every change is complete or not there at all, so stopping at once is safe. At
    // worst, an AI key that was being changed has to be entered again.
    tokio::select! {
        result = ending => result.map_err(|error| internal("JobHelm had to stop", &error))?,
        result = tokio::signal::ctrl_c() => {
            result.map_err(|error| internal("JobHelm cannot listen for Ctrl+C", &error))?;
        }
    }
    // Its last step must not come after the file was tidied.
    stop.store(true, Ordering::Relaxed);
    let _ = renewing.await;
    // Waits for a change that is being written, and leaves one tidy file.
    app.with_store(Store::tidy_up).await
}

/// Does one thing with the stored data.
async fn perform(command: Command, app: &App, out: &mut dyn Write) -> Result<ExitCode, Problem> {
    match command {
        Command::Refresh => refresh(app, out).await,
        Command::Mail {
            command: MailCommand::Sync,
        } => sync_mail(app, out).await,
        Command::Cv {
            command: CvCommand::Check { file, job },
        } => check_cv(app, &file, job.as_deref(), out).await,
        Command::List => list(app, out).await,
        Command::Export => {
            let applications = app.with_store(|store| store.applications()).await?;
            let csv = export::csv(&applications)
                .map_err(|error| Problem::new(Kind::Internal, format!("Export failed: {error}")))?;
            write(out, &csv)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Backup { file } => {
            let to = file.clone();
            app.with_store(move |store| store.backup(&to)).await?;
            print(out, &format!("Saved a copy to {}\n", file.display()))?;
            print(out, "Passwords and keys are not in it.\n")?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Restore { file } => {
            let done = data::restore_file(app, file).await?;
            let held = format!(
                "{}, {}, and {}",
                count(done.now.applications, "application", "applications"),
                count(done.now.jobs, "job", "jobs"),
                count(done.now.people, "person", "people"),
            );
            print(out, &format!("Restored {held}.\n"))?;
            let before = if done.previous_damaged {
                "Your data from before was damaged. Nothing was deleted: it is in"
            } else {
                "Your data from before is in"
            };
            print(out, &format!("{before} {}\n", done.previous))?;
            if let Some(warning) = done.warning {
                print(out, &format!("{warning}\n"))?;
            }
            if done.reconnect_ai || !done.reconnect_mail.is_empty() {
                print(
                    out,
                    "For your safety, a backup never brings back sign-ins. Connect your email and \
                     AI help again in Settings.\n",
                )?;
            }
            Ok(ExitCode::SUCCESS)
        }
        // Answered before anything was opened.
        Command::Where | Command::Licenses | Command::Shortcut { .. } => Ok(ExitCode::SUCCESS),
    }
}

// Starting

fn data_folder(chosen: Option<&Path>) -> Result<PathBuf, Problem> {
    if let Some(folder) = chosen {
        return Ok(folder.to_owned());
    }
    directories::ProjectDirs::from("", "", "JobHelm")
        .map(|folders| folders.data_dir().to_owned())
        .ok_or_else(no_home)
}

fn no_home() -> Problem {
    Problem::new(
        Kind::Internal,
        "JobHelm cannot find your home folder. Choose a folder with --data-dir.",
    )
}

/// Opens the data folder, which only this user of the computer can read.
fn open_app(
    folder: &Path,
    services: Arc<dyn Services>,
    secrets: &SecretsFor,
    open: fn(&Path) -> Result<Store, StoreError>,
    target: &Target,
) -> Result<App, Problem> {
    let failed = |error: io::Error| {
        Problem::new(
            Kind::Internal,
            format!(
                "JobHelm cannot use the folder {} ({error}).",
                folder.display()
            ),
        )
    };
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    let mut options = fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    {
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    builder.create(folder).map_err(failed)?;
    data::clean_up(folder);
    let database = folder.join(DATABASE);
    options.open(&database).map_err(failed)?;
    let secrets = secrets(folder).map_err(failed)?;
    let store = open(&database).map_err(|error| {
        if error.is_damage() {
            is_damaged(&database, folder, target)
        } else {
            error.into()
        }
    })?;
    Ok(App::new(store, folder.to_owned(), services, secrets))
}

/// Says how to go on when the data cannot be opened.
fn is_damaged(database: &Path, folder: &Path, target: &Target) -> Problem {
    let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
    let (terminal, run) = if cfg!(windows) {
        ("PowerShell", "& ")
    } else {
        ("a terminal", "")
    };
    Problem::new(
        Kind::Internal,
        format!(
            "The file with your data is damaged, so JobHelm cannot open it: {}\n\
             Nothing was deleted. To go back to a backup, type this in {terminal}, with the \
             name of your backup at the end:\n\
             {run}\"{}\" --data-dir \"{}\" restore \"jobhelm-backup.db\"\n\
             JobHelm then keeps the damaged file under another name.",
            database.display(),
            target.program.display(),
            folder.display(),
        ),
    )
}

fn address_of(listener: &TcpListener) -> Result<String, Problem> {
    let address = listener
        .local_addr()
        .map_err(|error| internal("JobHelm could not start", &error))?;
    Ok(format!("http://{address}"))
}

/// Opens the browser. When that fails after a start without a terminal, a window says so.
fn show(
    out: &mut dyn Write,
    url: &str,
    cli: &Cli,
    parts: &Parts,
) -> Result<Option<JoinHandle<()>>, Problem> {
    if cli.no_open || (parts.open_browser)(url).is_ok() {
        return Ok(None);
    }
    print(
        out,
        "JobHelm could not open your browser. Open the address above yourself.\n",
    )?;
    let show_problem = parts.show_problem;
    let text = format!(
        "JobHelm is running, but could not open your browser. Open this address yourself: {url}"
    );
    Ok(cli
        .in_background
        .then(|| tokio::task::spawn_blocking(move || show_problem(&text))))
}

/// The address of the JobHelm that already has this port. Any other reason for
/// not getting the port is a problem.
async fn running_copy(
    address: SocketAddr,
    folder: &Path,
    error: &io::Error,
) -> Result<String, Problem> {
    if error.kind() != io::ErrorKind::AddrInUse {
        return Err(internal("JobHelm could not start", error));
    }
    let code = folder_code(folder);
    let neighbour = blocking(move || ask_who(address, &code)).await?;
    let port = address.port();
    let other = port.checked_add(1).unwrap_or(DEFAULT_PORT);
    let who = match neighbour.unwrap_or(Neighbour::Stranger) {
        Neighbour::SameData => return Ok(format!("http://{address}")),
        Neighbour::OtherData => "JobHelm is already running with another data folder, on",
        Neighbour::Stranger => "Another program is using",
    };
    Err(Problem::new(
        Kind::Conflict,
        format!("{who} port {port}. Close it, or start JobHelm with --port {other}."),
    ))
}

/// Who has the port.
enum Neighbour {
    SameData,
    OtherData,
    Stranger,
}

/// Asks whoever has the port what it is.
fn ask_who(address: SocketAddr, folder_code: &str) -> io::Result<Neighbour> {
    const PATIENCE: Duration = Duration::from_secs(2);
    const ENOUGH: u64 = 8 * 1024;
    let mut stream = TcpStream::connect_timeout(&address, PATIENCE)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let request =
        format!("GET /api/health HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes())?;
    let mut answer = Vec::new();
    stream.take(ENOUGH).read_to_end(&mut answer)?;
    let answer = String::from_utf8_lossy(&answer);
    let is_jobhelm = answer.starts_with("HTTP/1.1 200") && answer.contains(r#""app":"jobhelm""#);
    Ok(match (is_jobhelm, answer.contains(folder_code)) {
        (true, true) => Neighbour::SameData,
        (true, false) => Neighbour::OtherData,
        (false, _) => Neighbour::Stranger,
    })
}

// Commands

async fn refresh(app: &App, out: &mut dyn Write) -> Result<ExitCode, Problem> {
    let status = boards::refresh(app).await?;
    if status.total == 0 {
        print(
            out,
            "You have no job boards yet. Start jobhelm and add one.\n",
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    let (boards, jobs) = (
        count(status.read, "board", "boards"),
        count(status.added, "new job", "new jobs"),
    );
    if status.skipped < status.total {
        print(out, &format!("Read {boards}. Found {jobs}.\n"))?;
    }
    if status.skipped > 0 {
        let skipped = count(status.skipped, "board was", "boards were");
        let boards = boards::list(app).await?;
        let next = boards.iter().filter_map(|board| board.next_read).min();
        let again = next.map_or_else(
            || "They can be read again now.".to_owned(),
            |next| format!("The next one can be read on {}.", moment(next)),
        );
        print(
            out,
            &format!("{skipped} left alone, because of a read a short while ago. {again}\n"),
        )?;
    }
    for failure in &status.failures {
        print(out, &format!("{}: {}\n", failure.company, failure.error))?;
    }
    Ok(success_if(status.failures.is_empty()))
}

async fn sync_mail(app: &App, out: &mut dyn Write) -> Result<ExitCode, Problem> {
    let added = mail::sync(app).await?;
    let added = u32::try_from(added).unwrap_or(u32::MAX);
    let messages = count(added, "new message", "new messages");
    print(out, &format!("Found {messages} about your applications.\n"))?;
    if added > 0 {
        print(out, "Start jobhelm to look at them.\n")?;
    }
    let failures = mail::status(app).await?.failures;
    for failure in &failures {
        let folder = failure.folder.as_deref().unwrap_or("all folders");
        print(
            out,
            &format!("{}, {folder}: {}\n", failure.address, failure.error),
        )?;
    }
    Ok(success_if(failures.is_empty()))
}

async fn list(app: &App, out: &mut dyn Write) -> Result<ExitCode, Problem> {
    let applications = app.with_store(|store| store.applications()).await?;
    if applications.is_empty() {
        print(out, "You have no applications yet.\n")?;
    }
    for application in &applications {
        let draft = &application.draft;
        let mut line = format!(
            "{:<10}  {}, {}",
            export::stage_name(draft.stage),
            draft.company,
            draft.role
        );
        if !draft.next_action.is_empty() {
            line.push_str("  Next: ");
            line.push_str(&draft.next_action);
        }
        if let Some(on) = draft.next_action_on {
            line = format!("{line} ({on})");
        }
        line = line.replace('\n', " ");
        line.push('\n');
        print(out, &line)?;
    }
    Ok(ExitCode::SUCCESS)
}

async fn check_cv(
    app: &App,
    file: &Path,
    job: Option<&str>,
    out: &mut dyn Write,
) -> Result<ExitCode, Problem> {
    let job = match job {
        Some(job) => Some(job_description(app, job).await?),
        None => None,
    };
    let cv = read_document(file).await?;
    let review = cv::check(app, cv, job).await?;
    print(out, &describe_review(&review))?;
    Ok(ExitCode::SUCCESS)
}

async fn read_document(file: &Path) -> Result<CvText, Problem> {
    let bytes = fs::read(file).map_err(|error| unreadable(file, &error))?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    cv::read(name.into_owned(), bytes).await
}

/// What to compare a CV with: the job behind a link, without the employer's
/// name, or the text of a file.
async fn job_description(app: &App, job: &str) -> Result<String, Problem> {
    if !job.starts_with("https://") && !job.starts_with("http://") {
        let file = Path::new(job);
        let is_document = file.extension().is_some_and(|extension| {
            extension.eq_ignore_ascii_case("pdf") || extension.eq_ignore_ascii_case("docx")
        });
        return if is_document {
            Ok(read_document(file).await?.text)
        } else {
            fs::read_to_string(file).map_err(|error| unreadable(file, &error))
        };
    }
    let url = job.to_owned();
    if let Some(stored) = app.with_store(move |store| store.job_by_url(&url)).await? {
        // The employer may have changed it since. What is stored is used either way.
        if boards::is_set_aside(app, &stored).await? {
            boards::read_for_job(app, stored.posting.source).await?;
        }
    }
    if let Some(saved) = saved_job(app, job).await? {
        return Ok(saved);
    }
    // JobHelm only visits job boards, so a link elsewhere is not followed.
    let missing = || {
        Problem::invalid(
            "JobHelm could not find that job. Save its description to a text file, and use that \
             file instead of the link.",
        )
    };
    let key = app.services().board_key(job).ok_or_else(missing)?;
    let read = boards::read_for_job(app, key).await?;
    if let Some(next_read) = read.too_soon_until {
        return Err(Problem::new(
            Kind::Conflict,
            format!(
                "JobHelm asked this board for its jobs a short while ago, and does not have that \
                 one. The board can be read again on {}. To go on now, save the job's description \
                 to a text file, and use that file instead of the link.",
                moment(next_read)
            ),
        ));
    }
    saved_job(app, job).await?.ok_or_else(|| {
        read.error
            .map_or_else(missing, |error| Problem::new(Kind::Outside, error))
    })
}

/// What to compare a CV with, when the job behind a link is saved.
async fn saved_job(app: &App, link: &str) -> Result<Option<String>, Problem> {
    let url = link.to_owned();
    let Some(job) = app.with_store(move |store| store.job_by_url(&url)).await? else {
        return Ok(None);
    };
    let choice = JobChoice {
        job_id: Some(job.id),
        ..JobChoice::default()
    };
    let job = cv::chosen_job(app, choice).await?;
    Ok(job.map(|job| job.without_company()))
}

fn describe_review(review: &CvReview) -> String {
    let mut text = vec![format!(
        "Score: {} out of 100\n{}\n",
        review.score, review.note
    )];
    for finding in &review.findings {
        text.push(format!("\n- {}\n", finding.message));
        for (label, detail) in [("Where", &finding.location), ("What to do", &finding.fix)] {
            if !detail.is_empty() {
                text.push(format!("  {label}: {detail}\n"));
            }
        }
    }
    let keywords = || review.job.iter().flat_map(|job| &job.keywords);
    let found: Vec<String> = keywords()
        .filter_map(|keyword| Some(format!("- {}: {}\n", keyword.term, keyword.line.as_ref()?)))
        .collect();
    if !found.is_empty() {
        text.push(format!("\nWords found in your CV:\n{}", found.concat()));
    }
    if !review.missing.is_empty() {
        text.push(format!(
            "\nWords JobHelm did not find: {}\n{}\n",
            review.missing.join(", "),
            "This is about words, not about you. If one applies to you and is only worded \
             differently, use the job's word.",
        ));
    }
    if !review.possible.is_empty() {
        text.push(format!(
            "\nJobHelm is not sure. Do these apply to you? {}\n",
            review.possible.join(", ")
        ));
    }
    if let Some(job) = &review.job {
        for keyword in &job.keywords {
            if let Some(general) = &keyword.general {
                text.push(format!(
                    "\nYour CV says \"{general}\". If \"{}\" is true for you, say so.\n",
                    keyword.term
                ));
            }
        }
        text.push(format!("\n{}\n", job.advice));
        text.push("\nThis list is a start. Read the posting too.\n".into());
    }
    text.concat()
}

// Printing

/// Writes text that may come from a website or an email. Control characters are
/// left out, since a terminal can obey them.
fn print(out: &mut dyn Write, text: &str) -> Result<(), Problem> {
    let text: String = text
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    write(out, text.as_bytes())
}

fn write(out: &mut dyn Write, bytes: &[u8]) -> Result<(), Problem> {
    match out.write_all(bytes).and_then(|()| out.flush()) {
        // The reader has seen enough, as with `jobhelm list | head`.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result.map_err(|error| internal("JobHelm could not write its answer", &error)),
    }
}

/// A moment as the user would say it, such as "1 January at 14:30".
fn moment(at: Timestamp) -> String {
    at.to_zoned_datetime(TimeZone::system())
        .strftime("%-d %B at %H:%M")
        .to_string()
}

fn count(number: u32, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

const fn success_if(good: bool) -> ExitCode {
    if good {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn internal(what: &str, error: &io::Error) -> Problem {
    Problem::new(Kind::Internal, format!("{what} ({error})."))
}

fn unreadable(file: &Path, error: &io::Error) -> Problem {
    Problem::invalid(format!(
        "JobHelm could not read {} ({error}).",
        file.display()
    ))
}
