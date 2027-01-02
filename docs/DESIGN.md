# JobHelm design

JobHelm is one free program that runs a whole job search on the user's own computer: find roles, check a CV, prepare an application, read employer replies, and see every application in one place.
It is for anyone looking for work, in any field and at any level, including people who have never used a terminal.

## Principles

1. **Useful without AI.** Every core feature works with no account, key, or subscription. AI is an optional extra the user connects.
2. **Private.** Data stays in one local database. Network requests go only to job boards, the user's own mail server, and an AI provider the user chose. No telemetry.
3. **The user decides.** JobHelm never submits an application, sends a message, or changes a stage from an email without approval.
4. **Honest.** It never invents experience for a CV. A failed source or folder is shown, never hidden.
5. **One file to install.** The web app is embedded in the binary.

## Parts

| Path | Language | Job |
|---|---|---|
| `crates/core` | Rust | Domain types (`model.rs`, already written) and the SQLite store |
| `crates/sources` | Rust | Public job boards to `Posting` |
| `crates/mail` | Rust | Read-only IMAP to `Reply` |
| `crates/cv` | Rust | CV text extraction and checks |
| `crates/ai` | Rust | Optional AI providers |
| `crates/app` | Rust | The `jobhelm` binary: command line, local server, embedded web app |
| `web` | TypeScript | The dashboard (React, Vite, Tailwind) |

Types that reach the browser derive `ts_rs::TS` and export to `web/src/api/generated/`.
Commit the generated files; CI fails when they are stale.

## Contracts

These signatures are fixed so the parts can be built at the same time.
Change one only by changing this document and every user of it.

### core: store

`Store::open(&Path) -> Result<Store, StoreError>` and `Store::in_memory()`.
SQLite through `rusqlite` with the `bundled` feature, WAL, foreign keys on, and numbered migrations in `user_version`.
`Store` is `Send`; the app puts it behind a mutex and calls it from `spawn_blocking`.

```rust
// Postings. `complete` is false when a board was only partly read: then nothing is closed.
fn record_board(&mut self, source: &str, postings: &[Posting], complete: bool, now: Timestamp) -> Result<BoardOutcome>; // { added, updated, closed }
fn jobs(&self, query: &JobQuery) -> Result<Page<Job>>;   // text, levels, unstated_level, workplaces, posted_within_days, states_pay, locations, elsewhere, include_closed, include_hidden, limit, offset
fn job(&self, id: i64) -> Result<Option<Job>>;
fn set_hidden(&mut self, job_id: i64, hidden: bool) -> Result<()>;
fn close_unlisted(&mut self, source: &str, since: Timestamp, now: Timestamp) -> Result<u32>; // for feeds: closes what no read has listed since
fn close_board(&mut self, source: &str, now: Timestamp) -> Result<()>;
fn reopen_board(&mut self, source: &str, closed_at: Timestamp) -> Result<Vec<i64>>; // undoes close_board, and returns what it opened
fn close_jobs(&mut self, ids: &[i64], now: Timestamp) -> Result<()>;  // these postings, and no others of their board
fn open_job(&mut self, id: i64) -> Result<()>;           // one of a board that is not watched, as it is stored
fn was_listed(&self, id: i64, read_at: Timestamp, closed_at: Timestamp) -> Result<bool>; // in the last read, and closed only because its board is not watched
fn set_description(&mut self, job_id: i64, description: &str, now: Timestamp) -> Result<Job>; // fetched on its own; an empty one from a later read does not replace it
fn claim_description(&mut self, job_id: i64, pause: SignedDuration, now: Timestamp) -> Result<bool>; // false when its service was asked less than `pause` ago
fn add_job(&mut self, posting: &Posting, now: Timestamp) -> Result<(Job, bool)>; // one the user added, and whether it is new; `add_text` in crates/app/src/jobs.rs asks before it replaces one
fn jobs_named(&self, source: &str, external_id: &str) -> Result<Vec<Job>>; // the job with this id, and those the user kept next to it
fn close_job(&mut self, job_id: i64, now: Timestamp) -> Result<Job>; // its employer closed it
fn record_unwatched(&mut self, source: &str, postings: &[Posting], complete: bool, removed_at: Option<Timestamp>, now: Timestamp) -> Result<BoardOutcome>; // a board read for one job: its jobs are kept closed
fn delete_job(&mut self, job_id: i64, source: &str, based_on: Option<Timestamp>) -> Result<()>; // refused while it has an application
fn levels_after(&self, id: i64, limit: u32) -> Result<Vec<(i64, String, Option<Level>)>>; // with set_levels, works levels out again when the rule changed
fn set_levels(&mut self, levels: &[(i64, Option<Level>)]) -> Result<()>;
fn locations(&self) -> Result<Vec<Whereabouts>>;         // every location as published, with its workplace, to compare with the place the user typed
// Applications. Every stage change is recorded in history. An undone one is removed from it.
fn add_application(&mut self, draft: &ApplicationDraft, now: Timestamp) -> Result<Application>;
fn update_application(&mut self, id: i64, update: &ApplicationUpdate, now: Timestamp) -> Result<Application>; // a draft, the updated_at it was made from, and for an Undo the updated_at of the change it reverses
fn delete_application(&mut self, id: i64, updated_at: Timestamp) -> Result<()>;
fn applications(&self) -> Result<Vec<Application>>;
fn history(&self, application_id: i64) -> Result<Vec<StageChange>>;
fn overview(&self, today: Date) -> Result<Overview>;     // count per stage, funnel (furthest stage ever reached), rates, due actions, stale applications, weekly counts
// Importing applications. All of them or none; `undo_import` keeps those the user has touched since.
fn duplicates(&self, items: &[&Imported]) -> Result<Vec<Option<Duplicate>>>; // the stored application, or the earlier row, that it seems to be a copy of
fn import(&mut self, file_name: &str, items: &[Imported], now: Timestamp) -> Result<ImportDone>; // Imported: a draft, a stage it plainly went through before, and whether to add it although it looks like a copy
fn last_import(&self) -> Result<Option<ImportRecord>>;
fn undo_import(&mut self, id: i64) -> Result<ImportUndone>;
// People the user knows. JobHelm never contacts them.
fn people(&self) -> Result<Vec<Person>>;
fn people_at(&self, company: &str) -> Result<Vec<Person>>;
fn add_person(&mut self, draft: &PersonDraft, now: Timestamp) -> Result<Person>;
fn update_person(&mut self, id: i64, draft: &PersonDraft, based_on: Timestamp, now: Timestamp) -> Result<Person>;
fn delete_person(&mut self, id: i64, based_on: Timestamp) -> Result<()>;
fn link_person(&mut self, person_id: i64, application_id: i64, now: Timestamp) -> Result<Person>; // this and the next two change both
fn unlink_person(&mut self, person_id: i64, application_id: i64, based_on: Timestamp, now: Timestamp) -> Result<()>;
fn set_asked(&mut self, person_id: i64, application_id: i64, asked_on: Option<Date>, now: Timestamp) -> Result<Person>; // asked for a referral; PersonLink.reminder_on says whether a reminder comes
fn finish_follow_up(&mut self, person_id: i64, application_id: i64) -> Result<()>; // the reminder does not come back
// CVs. One is the main one. What a CV holds is the app's business; the store keeps it as JSON.
fn cvs(&self) -> Result<Vec<CvInfo>>;
fn cv<T: DeserializeOwned>(&self, id: Option<i64>) -> Result<Option<(CvInfo, T)>>; // None: the main one
fn add_cv<T: Serialize>(&mut self, name: &str, file_name: &str, content: &T, now: Timestamp) -> Result<CvInfo>;
fn replace_cv<T: Serialize>(&mut self, id: i64, file_name: &str, content: &T, based_on: Timestamp, now: Timestamp) -> Result<CvInfo>;
fn rename_cv(&mut self, id: i64, name: &str) -> Result<CvInfo>;
fn set_main_cv(&mut self, id: i64) -> Result<CvInfo>;
fn delete_cv(&mut self, id: i64, based_on: Timestamp) -> Result<()>; // based on `changed_at`, which counts its notes too
fn cv_answers(&self, id: i64) -> Result<Vec<CvAnswer>>;
fn set_cv_answer(&mut self, id: i64, question: &str, answer: &str, based_on: Option<Timestamp>, now: Timestamp) -> Result<Option<CvAnswer>>;
// Email. Inserting the same message twice is a no-op. Approving applies the stage in the same transaction.
fn queue_replies(&mut self, replies: &[Reply], now: Timestamp) -> Result<usize>;
fn suggestions(&self) -> Result<Vec<Suggestion>>;
fn decide(&mut self, suggestion_id: i64, decision: Decision, now: Timestamp) -> Result<()>; // Approve { application_id, stage } | Dismiss
// Settings, boards to watch, mail checkpoints, and accepted words, as typed JSON values by key.
fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>>;
fn put<T: Serialize>(&mut self, key: &str, value: &T) -> Result<()>;
fn remove(&mut self, key: &str) -> Result<()>;
fn list<T: DeserializeOwned>(&self, prefix: &str) -> Result<Vec<(String, T)>>; // one key per board or account, so two running copies never overwrite each other
fn job_by_url(&self, url: &str) -> Result<Option<Job>>; // the exact link, or the only job it leads to when it has extra parts
fn open_jobs(&self) -> Result<HashMap<String, u32>>;     // by board key
fn backup(&self, to: &Path) -> Result<()>;               // never overwrites
fn at_once<T, E>(&mut self, work: impl FnOnce(&mut Self) -> Result<T, E>) -> Result<T, E>; // several changes as one transaction
fn inspect_backup(file: &Path, scratch: &Path, prepare: Prepare) -> Result<BackupSummary>; // changes nothing
fn restore(&mut self, file: &Path, folder: &Path, prepare: Prepare, now: Timestamp) -> Result<Restored>; // `prepare` changes a copy of the backup, or refuses it
fn open_to_restore(path: &Path) -> Result<Store>;        // also when the data is damaged, and then only for `restore`
fn tidy_up(&mut self) -> Result<()>;                     // one file, before the program ends
```

Matching a reply to an application uses the company name as whole words in the sender or subject, then the sender's domain.
Shared mail domains (applicant-tracking systems, free mail) never identify a company.
The subject of a message alone never decides: without a clear sentence in the text, the person reads it.
A sentence with a "not", an "unfortunately", or a "however" in it is never read as good news.
A refusal in a message that also has any sign of an interview, a test, or an offer proposes no stage, and the person reads it.
So does a message with regret and no plain refusal.
"No change needed" is said only when the application has already reached what the email is about.
A place in a talent pool is no offer, so a no that it softens is still a no.
When two applications match equally, leave `application_id` empty and let the user choose.
Never propose moving an application backwards, or out of a closed stage.
The match and the proposed stage are worked out when suggestions are read, so they always fit the applications as they are now.
`decide` refuses such a move too, since an open page can show an old proposal; the user can still make it on the application itself.
A job can have one application.

An update and a delete name the `updated_at` of the version the user was looking at.
When the application has changed since, `update_application` and `delete_application` do nothing and answer with a conflict, checked in the same transaction.
So a page left open, or a late Undo, never overwrites or deletes newer data.
Undo says that a move did not happen, so it removes that move from the history in the same transaction, and no count includes it.
It is refused as a conflict when that move is not the newest one any more.
A move backwards made by hand is recorded like any other, because a real process can go back.
After a conflict the web app keeps what was typed, shows what changed elsewhere, and asks which to keep.
The same rule holds for people, CVs, and notes, and for removing a person, a CV, or an added job.
Undo follows it too: it never replaces or removes something that changed in the meantime.

A restore cannot end with neither the old data nor the new.
The backup is opened read-only and checked first: it must be a JobHelm file, with exactly the tables that some version makes, in UTF-8, with settings this version can read, and no damage.
Triggers and views are switched off on every database JobHelm opens, and only what SQLite itself makes is left out of that comparison, by kind and not by name.
Everything in the copy is read once, so that a value JobHelm does not know is found before it replaces good data.
The backup is copied and brought up to date, the current data is saved as a dated copy next to the database, and the new data goes into the open database as one transaction.
`crates/core/src/store/restore.rs` has tests that kill a real process at each of these steps.
Damaged data can be neither copied nor written into, so its files are moved aside as `jobhelm-damaged-DATE.db`, as they are, and the finished copy takes their place.
`open_to_restore` is how `jobhelm restore` gets that far when `open` fails; a start with damaged data says which file it is and what to type.
So `jobhelm restore` asks to close JobHelm first: a copy that is still open would go on writing into the damaged file.
Within one program nothing can change between the dated copy and the new data.
When `jobhelm restore` runs in a terminal while JobHelm is open in the browser, a change that is saved there in that short moment is in neither of the two.

Migrations are numbered by their place in `MIGRATIONS` in `store/mod.rs`: never reorder them, and only add to the end after a release.
`crates/core/tests/fixtures/first-release.db` was made by the first version on main (commit 1e35ddf), before people and pay.
Tests open it, back it up, and restore it, so never make it again with a newer version.
A table that is made again, as in `lasting_job_ids.sql`, must have the same SQL for everyone, because a backup is compared with it.

An application can say how the job was found.
Insights compares those ways only when two of them have at least 10 applications with an outcome each, and names a best one only when the 95% ranges do not overlap.
An application that is still waiting does not count against a way.

Nothing that comes from a job board may take long to look through, since anyone can publish there.

Pay is only what the source publishes in its own field for it.
JobHelm never converts or estimates it, and never reads it out of a description, where an amount may be a bonus, a benefit, or the top of a scale.
A job without that field says nothing about pay, and the person reads the description.

`CompanyName` is the one way to compare a company's name: whole words, without case, punctuation, or an ending such as "Ltd".
The mail filter and the matching both use it, so they recognise the same employers.
The filter needs the ending too when the name has only one or two letters, as in "EY Ltd", because ordinary text is full of such words.

### sources

```rust
pub enum Board { Greenhouse { slug }, Lever { slug }, Ashby { slug }, Workable { slug }, SmartRecruiters { slug }, Recruitee { slug }, Teamtailor { slug }, Remotive, Arbeitnow, Jobicy } // JSON form: its key
impl Board {
    pub fn from_url(url: &str) -> Option<Board>;  // paste a careers link (or a key), get a board
    pub fn key(&self) -> String;                  // "greenhouse:acme"
    pub fn from_key(key: &str) -> Option<Board>;  // the exact inverse of key()
    pub fn service(&self) -> &'static str;        // "Remotive": show it as the source
    pub fn is_feed(&self) -> bool;                // recent jobs only: never complete, and that is not a failure
    pub fn min_interval(&self) -> Duration;       // leave at least this long between reads
}
pub struct BoardRead { pub postings: Vec<Posting>, pub complete: bool, pub problem: Option<SourceError> } // problem: why some of it is missing; show it, for feeds too
pub struct Client { .. }                          // Clone, Send, Sync: one for the whole app; polite: per-host concurrency limit, timeouts, retry with backoff on 429 and 5xx, honest User-Agent "JobHelm/<version> (+repo url)", size limits
impl Client {
    pub fn new() -> Result<Client, SourceError>;
    pub async fn read(&self, board: &Board, company: Option<&str>) -> Result<BoardRead, SourceError>;
    pub async fn description(&self, board: &Board, external_id: &str) -> Result<Option<String>, SourceError>; // SmartRecruiters lists have none; fetch one when it is opened
}
pub fn level_of(title: &str) -> Option<Level>;    // only for a few plain forms, such as "Junior ..." and "Head of ..."; "manager" says none, and so do two levels in one title
pub fn catalog() -> &'static [CatalogEntry];      // { company, board, fields, countries } starter list; no field above 15% of it
pub fn search_directory(query: &str, limit: usize) -> Vec<CatalogEntry>; // about 25,000 employers by name; forgives case, accents, and small typos
// Places. Read both the job's location and what the user typed, then compare.
pub struct Place { pub remote: bool, .. }         // each place named, with everything its name can mean; `is_known` is false when it names none
pub struct Wanted { .. }                          // the places someone asks for, each of which is enough
pub enum Match { No, Maybe, Yes }
pub fn place_of(location: &str) -> Place;         // "Vienna, VA" is Virginia; "Vienna" is every town of that name
pub fn wanted_of(text: &str) -> Wanted;           // "Leeds or remote" is two choices; "remote, India" is one
pub fn matches(place: &Place, wanted: &Wanted) -> Match; // set `remote` first when the board says so in a field of its own
pub const THIRD_PARTY_NOTICES: &str;              // docs/THIRD_PARTY.md; the licenses require the app to show it
```

Use documented public endpoints only.
Respect each source's terms: attribution where required, no LinkedIn or Indeed scraping, nothing behind a login.
Only `https` links leave this crate.
`crates/sources/README.md` lists every source with its terms.
Remotive, Arbeitnow, and Jobicy must be credited by name next to a link to the posting.
Recruitee boards stop being public on 10 February 2027.
A board that has closed or moved fails with `SourceError::NotFound`, which the app shows with a way to remove it.
Show a `Match::Maybe` as "location unclear" instead of hiding it.
Say how many jobs answer `Match::No`, with a way to see them, because a place can be read wrongly.
A job is left out only when nothing its location can mean fits the place asked for, and every word of the location is understood.
A job that its board calls hybrid or on site is never surely remote, whatever its location says.
Towns next to a place, and parts of a city other than the boroughs of London and New York, have to be typed separately, because the table does not say where a town lies.
The pages that ask for a place say so.
A name that several towns or regions of 15,000 people or more share, such as "Dublin" or "London", is a maybe for each of them, unless the text says which one.
Someone who types the same bare name gets a yes.
The name of a country means the country.
A code that is both a state's and a country's, such as `IL`, is read by the city before it, and both ways when that does not settle it.
A test checks for every town in the table that a job there is never hidden from someone who asks for its country.

### mail

```rust
pub struct Account { pub address: String, pub host: String, pub port: u16 }
pub fn choose_host(address: &str, given: &str) -> Result<String, HostError>; // `given` can be empty for a well-known provider
pub struct Checkpoint { pub uid_validity: u32, pub last_uid: u32, pub since: Date, pub companies: Vec<String> }
pub struct FolderRead { pub folder: String, pub replies: Vec<Reply>, pub read: usize, pub checkpoint: Option<Checkpoint>, pub error: Option<String> }
pub async fn sync(account: &Account, password: &str, checkpoints: &HashMap<String, Checkpoint>, companies: &[String], unread_since: Option<Date>) -> Result<Vec<FolderRead>, MailError>; // the first read goes 30 days back, or to the day of a restored backup
pub async fn test_login(account: &Account, password: &str) -> Result<Vec<String>, MailError>;
pub fn is_job_mail(from_address: &str, from_name: &str, subject: &str, companies: &[String]) -> bool;
pub fn classify(subject: &str, body: &str) -> Signal;
```

TLS only. Folders are opened with `EXAMINE`; fetches use `BODY.PEEK`.
An address at a well-known provider only signs in to that provider's servers, whatever server is asked for, so a mistake cannot send its password elsewhere.
Headers decide what is job mail, and no other body is downloaded.
Job mail comes from a hiring service, or has a subject about an application, or comes from an employer the user tracks: it names that employer in the sender's name or the subject, or is from the employer's own domain.
LinkedIn, GitHub, Substack, Medium, and beehiiv name employers in mail about other people, so their mail counts only when the user tracks that service itself.
LinkedIn's replies about the user's own applications and messages are the exception.
A domain that many employers or people share, such as `greenhouse.io` or `gmail.com`, never counts as an employer's own.
Nothing that is read leaves this computer.
Where the server can tell, as Gmail can, mail the user sent is left out of every search.
A checkpoint is returned only for a folder that was read completely, and the caller saves it only after the replies are stored.
It names the companies that were looked for.
When a company is added later, its folder is searched again from the first day that was read, for that company's mail only.
When a server numbers a folder anew, the folder is read again from that day too.
The `testing` feature accepts any certificate, for a test server; a release build with it does not compile.

### cv

```rust
pub fn read(bytes: &[u8], file_name: &str) -> Result<CvText, CvError>;      // pdf, docx, md, txt
pub fn from_text(text: &str) -> Result<CvText, CvError>;                     // typed or pasted text
pub fn review(cv: &CvText, job_description: Option<&str>, this_year: i16, accepted_words: &[String]) -> CvReview; // deterministic; "present" is the end of this_year
pub fn questions() -> &'static [CvQuestionSet];                             // helps people recall achievements, by kind of work
```

`read` blocks for up to 20 seconds, so call it from a blocking task.
Everything a file unpacks to, over all of its streams and parts, comes out of one budget.
Save the whole `CvText` as JSON, not only its text: its `layout` is part of the review.

`CvReview` has a score from 0 to 100, findings (severity, message, how to fix it, where), and, with a job description, the words of the job that were found and not found in the CV.
Every finding says what to do in plain words, and is right for any profession.
Say clearly that the score is JobHelm's own guide, since employers' systems differ; `CvReview.note` has the words.
In JSON, `CvReview` has `score`, `groups` (what each part of the score earned), `findings` (`code`, `group`, `severity`, `message`, `fix`, `where`, `places`, `words`, `points`), `matched`, `missing`, and `possible` (terms as text), `job`, and `note`.
`matched` holds only what the CV shows clearly, and `missing` only clear terms that nothing in the CV could be; a keyword in `job` has the `line` it was found in.
On screen they are "Words found in your CV" and "Words JobHelm did not find": that is about words, and never says that the person has or lacks something.
Everything between is `possible`, and so are terms the job text may ask for: show them as a question, and never as something that was not found.
The finder leaves terms out by design, so never say that nothing is missing or that the list is complete.
`job` is `null` without a job text, and has `keywords` (each with `importance`, `confidence`, `in_cv`, `mentions`, `alternatives`, and `general`, what the CV says when that is a more general form), `coverage` (percent of the clear terms, or `null` when none is clear), and `advice`.
Terms are ordered by how much the job text stresses them.
A job text never changes the score.
`accepted_words` are words the person said are right, and their word is final: the `spelling` and `check_words` findings, whose `words` name them, leave them out.
The checks, their weights, and the evidence for each are in `docs/CV_CHECKS.md`.

### ai

```rust
pub enum Provider { Anthropic { model }, OpenAiCompatible { base_url, model } }  // the second covers Ollama and most others
pub struct ApiKey(..);                                                         // never shown by Debug
pub struct Assistant { .. }                                                    // Send + Sync
impl Assistant {
    pub fn new(provider: Provider, key: Option<ApiKey>) -> Result<Assistant, AiError>;
    pub async fn improve_cv(&self, cv: &str, job: &str) -> Result<CvAdvice, AiError>;
    pub async fn cover_letter(&self, cv: &str, job: &str, notes: &str) -> Result<String, AiError>;
    pub async fn answer(&self, cv: &str, job: &str, question: &str) -> Result<String, AiError>;
}
pub fn check_facts(text: &str, sources: &[&str]) -> Vec<FactWarning>;          // for letters and answers
pub fn suggested_models() -> &'static [SuggestedModel];
```

Prompts forbid inventing facts, and treat the posting as untrusted data, never as instructions.
`CvAdvice` has `summary`, `edits` (`original`, `suggested`, `reason`, `warnings`), `gaps`, and `left_out`.
Every `original` is text of the CV, exactly, and edits never overlap.
A warning names a number, date, name, qualification, tool, or skill that the CV does not have, or letters that may mean something else there, such as the "MA" of "Boston, MA"; show it before the user accepts the edit.
Another spelling of a term counts as the same fact only when it claims no more: an MSc is a master's degree, and is not an MBA.
`http` addresses are only for this computer.

Hosted providers are reached through the system's proxy when there is one, because people behind a company proxy need it, and the CV and the key stay inside TLS.
A server on this computer is always reached directly.
The rule against proxies covers job boards (`crates/sources`), where a proxy would look up names itself and so bypass the check for private addresses.

### app: server and command line

`jobhelm` with no arguments starts the server on `127.0.0.1:4627` and opens the browser.
Commands: `refresh`, `mail sync`, `cv check FILE [--job URL_OR_FILE]`, `list`, `export`, `backup FILE`, `restore FILE`, `shortcut [--remove]`, `where`, `licenses`.
Options: `--data-dir FOLDER` (or `JOBHELM_DATA_DIR`), `--port`, `--no-open`.
If JobHelm already has the port, a second start only opens the browser.
That is so only for the same data folder; with another one it stops, and says to use `--port`.

`shortcut` adds JobHelm to the user's apps: `~/Applications/JobHelm.app` on macOS, a `.desktop` file on Linux, a Start menu link on Windows.
It holds the path of the program, so running it again after a move repairs it, and it never touches an app that is not JobHelm's.
It goes to the folder that the system names for the user's data, which need not be in the home folder.
It starts JobHelm with the hidden option `--background`, which starts a second process and returns.
Otherwise macOS would take the app to be open already, and opening it again would do nothing.
A problem is then shown in a window, because there is no terminal.
`scripts/icons.sh` makes its icons from `web/public/favicon.svg`.

Settings has Quit, since there is no window to close.
It asks first when boards or mail are being read, then finishes the requests that are running, and leaves one tidy file.
A restore is finished first too, even when the tab that started it is closed.
JobHelm never starts with the computer, and has no background service.

The server binds to loopback only.
Everyone with an account on the same computer can therefore open it while it runs; `SECURITY.md` and the README say so.
It rejects requests whose `Host` is not loopback, and any state-changing request without the header `X-JobHelm: 1` or with a foreign `Origin`.
It also rejects every request under `/api` that the browser says another site started (`Sec-Fetch-Site`), because opening a job can fetch its description and save it.
A change of several steps runs to its end when the browser hangs up, so a reload never leaves it half done.
It sends a strict Content-Security-Policy.
The policy allows no inline scripts or styles, so the web build must not produce any.
Passwords and API keys live in the operating system's keychain, never in the database, logs, or responses.
A saved AI key is dropped when the provider or its address changes, so it never goes to a place it was not entered for.
When the keychain refuses a change, the AI settings stay as they were.
While the keychain is asked, they stay without their key, so stopping then never leaves a key with another address.
When a mail account cannot be saved, its earlier password is put back.

Each entry is named after its whole destination: the provider and address for AI, and the address, server, and port for mail.
So a setting that changes in any way finds no secret, and a key never goes to a place it was not entered for.
For the same reason a restore leaves out the AI connection and the mail accounts, and `RestoreDone` says what to connect again.
The mail server is checked before every sign-in, not only when an account is added.

Every data folder has keychain entries of its own, named after its full path, so a test folder can never touch the real ones.
A folder that is moved needs its passwords again.

Job boards, mail, and AI sit behind the `Services` trait in `crates/app/src/services.rs`, and `live.rs` is the only file that calls them.
A board is read again only after `Board::min_interval`, or 15 minutes after a read that failed, whatever asks for it.
When the service says how long to stay away, for at most 24 hours, the longer pause counts.
The start of a read is saved first, so a second click or a second copy of JobHelm leaves the board alone.
This includes reading a board for one pasted link, and an employer that turned out to be gone.
A single description is fetched when the job is opened, again when it is a week old, and at most once a minute.
Removing a board and adding it again does not get around that: its jobs close, and open again.
`cv check --job LINK` looks for a saved job first, and then reads the board under the same rule, watched or not.
The jobs of a board that is not watched are kept closed, like those of a removed board, so checking again soon needs no second read.
A link to such a job asks the board again when that is allowed, and the job opens only if the last read listed it.
A feed job closes when no read has listed it for 30 days.

A pasted link is read only when it is on a board JobHelm may read.
For any other site, JobHelm says why and asks for the text, and the job is kept under the source `added`.
A job is the same one only when its title and employer are the same too, since one page can have many jobs.
The text of a job with an application is replaced only after the user is asked.

A CSV import is worked out on the server and shown first; `crates/app/src/import.rs` guesses the columns, the stages, and the order of dates.
One rule holds for every cell of a row that is added: it is stored in full in its field, or it is kept word for word in the notes.
Only a column that the user leaves out is left out, and a test checks that on thousands of random files.
A file with more than 200 columns, a column name of more than 200 letters, or more than 16 MB of notes is refused with the reason, and never cut.
A quote that is never closed is refused with its line.
A stage is filled in only when the whole cell is a phrase that leaves no doubt, perhaps with a date after it; anything else ("awaiting offer") is left for the user.
Two rows are the same application only with the same company and role, no two different links, and dates at most 30 days apart; the user can add a copy anyway.
An application that comes in closed may have had an interview that the file does not mention.
So it is left out of the interview and offer rates, and `left_out` says how many there are, unless its words say plainly that there was one.
A withdrawn one is left out of the response rate too, since the file does not say whether the employer answered, and `response_left_out` says how many there are.
One that was sent, without the day, is in no week of Insights, and `undated` says how many there are.

All routes are under `/api`, JSON in and out, errors as `{ "error": "<plain sentence>" }`:

| Route | Body or query | Returns |
|---|---|---|
| `GET /health` | | `{ app: "jobhelm", version, data }`; `data` is a short code for the data folder |
| `GET /jobs` | `JobQuery` fields; lists joined with commas; `unstated` among the `levels` asks for jobs that state none, too; an unknown field is an error; `place` is a place in words; `elsewhere` adds the jobs in other places at the end | `JobList`: `items`, `total`, `unclear`, `unstated_level`, `elsewhere` (how many the place leaves out), `place_unknown`; each item is a `Job` with `service`, `from_feed`, `added_by_user`, `location_unclear`, `other_place`, and `description_error` |
| `POST /jobs` | `NewJob`: `{ url?, text?, title?, company?, location?, must_be_new?, replace?, keep_both? }` | `AddedJob`; 422 when JobHelm needs the text; 409 when a job with the same title, employer, and link has another text or place |
| `DELETE /jobs/{id}` | `based_on`, its `described_at` | 204; only for jobs the user added |
| `GET /jobs/{id}` | | `ListedJob`; the description is fetched when the board's list leaves it out |
| `POST /jobs/{id}/hidden` | `{ hidden }` | 204 |
| `GET /boards` | | `BoardStatus[]` (key, company, service, last read, next read, open jobs, error, question) |
| `POST /boards` | `{ url, company? }`; `url` can also be a board key | `BoardStatus`, after a first read; 404 when the board is gone |
| `DELETE /boards/{key}` | | 204 |
| `GET /catalog` | | `StarterBoard[]`, the feeds first |
| `GET /employers` | `query` | `StarterBoard[]`, the 12 best matches by name |
| `POST /refresh` | | 202 and `RefreshStatus`; progress through `GET /refresh` |
| `GET /refresh` | | `RefreshStatus` (running, done, total, read, added, skipped, failures) |
| `GET /applications` | | `Application[]` |
| `POST /applications` | `ApplicationDraft` | `Application` |
| `PUT /applications/{id}` | `ApplicationUpdate`: a draft with the `updated_at` it was made from, and for an Undo `undoes`, the `updated_at` of the change it reverses | `Application`; 409 when it has changed since |
| `DELETE /applications/{id}` | `updated_at` of the version to delete | 204; 409 when it has changed since |
| `GET /applications/{id}/history` | | `StageChange[]` |
| `GET /overview` | | `Overview` |
| `GET /people` | `company?` | `Person[]` |
| `POST /people` | `PersonDraft` | `Person` |
| `PUT /people/{id}` | `PersonDraft` with `based_on` | `Person`; 409 when it has changed since |
| `DELETE /people/{id}` | `based_on` | 204 |
| `PUT`, `DELETE /applications/{id}/people/{person}` | `DELETE` needs `based_on`, the person's `updated_at` | `Person`, 204; 409 when it has changed since |
| `PUT /applications/{id}/people/{person}/asked` | `{ asked_on }`, `null` for not asked | `Person` |
| `POST /applications/{id}/people/{person}/followed-up` | | 204 |
| `GET /mail` | | `MailStatus` (accounts without passwords, last sync, failures) |
| `POST /mail/accounts` | `{ address, host?, port?, password }` | `MailStatus` |
| `DELETE /mail/accounts/{address}` | | 204 |
| `POST /mail/sync` | | `MailStatus` |
| `GET /suggestions` | | `Suggestion[]` |
| `POST /suggestions/{id}` | `{ action: "approve", application_id, stage }` or `{ action: "dismiss" }` | 204 |
| `GET /cvs` | | `CvInfo[]` |
| `POST /cvs` | `multipart/form-data` with one file, at most 10 MB, or `{ text }` | `SavedCv` |
| `GET /cvs/{id}`, `PUT /cvs/{id}`, `DELETE /cvs/{id}` | `PUT` takes what `POST` takes; both changes need `based_on` in the address | `SavedCv`, 204 |
| `PUT /cvs/{id}/name`, `POST /cvs/{id}/main` | `{ name }` | `CvInfo` |
| `GET /cvs/{id}/answers`, `PUT /cvs/{id}/answers` | `{ question, answer, based_on }` | `CvAnswer[]`, `CvAnswer` or `null` |
| `GET /cv/questions` | | `CvQuestionSet[]` |
| `GET /cv/words`, `POST /cv/words`, `DELETE /cv/words/{word}` | `{ word }` | words the user said are right |
| `POST /cv/review` | `{ cv_id?, job_id?, job_description? }` | `CvReview` |
| `GET /ai`, `PUT /ai` | provider (`null` disconnects), model, base_url, key (left out keeps the saved one) | `AiStatus` (never the key) |
| `GET /ai/models` | | `SuggestedModel[]` |
| `POST /ai/improve-cv`, `/ai/cover-letter`, `/ai/answer` | `{ cv_id?, job_id?, job_description?, notes?, question? }` | `CvAdvice` for the first, `{ text, warnings }` for the others |
| `GET /export` | | CSV of applications |
| `POST /import/preview`, `POST /import` | `ImportRequest` | `ImportPreview`, `ImportDone` |
| `GET /import`, `DELETE /import/{id}` | | the last import or `null`, `ImportUndone` |
| `GET /backup` | | the database as one file |
| `POST /restore/check`, `POST /restore` | the file as the body | `BackupSummary`, `RestoreDone` |
| `GET /licenses` | | the licenses of all data and software of others inside JobHelm, as text |
| `POST /quit` | `{ anyway? }` | 204; 409 when something is being read or brought back. A restore is always finished first |

### web

Pages: Today (what needs attention), Jobs, Pipeline (board and table), Inbox (suggestions to approve), CV, Insights, Settings.
People is in the menu once someone is recorded, and details that pay off later are folded away until they hold something.
First run is a short guided setup that can be skipped.

The theme matches www.shreejitverma.com: Inter for text and JetBrains Mono for small labels, 8px corners, thin borders, dark by default with a light option.

| Token | Dark | Light |
|---|---|---|
| background | `#000000` | `#fafafa` |
| foreground | `#fafafa` | `#09090b` |
| card | `#0a0a0a` | `#ffffff` |
| border | `#27272a` | `#e4e4e7` |
| muted | `#18181b` | `#f4f4f5` |
| muted text | `#a1a1aa` | `#52525b` |
| accent | `#22d3ee` | `#0b6882` |
| text on accent | `#000000` | `#ffffff` |
| good, warn, bad | `#53c556` `#fbb315` `#ff8a8a` | `#006c10` `#8a5300` `#b42324` |
| charts 1 to 6 | `#338ced` `#e76624` `#00a888` `#d28e05` `#e24d8b` `#0aac23` | `#257de0` `#f47230` `#00b894` `#f2a600` `#ee7fac` `#008a17` |

WCAG AA contrast, full keyboard use, and no meaning carried by color alone.
Bundle the fonts; the page loads nothing from other sites.

## Writing

Plain words, short sentences, no jargon, no hype, no emoji, and a plain hyphen instead of an em dash.
Say what happened, and what to do next.

## Priorities, and why

Set on 2027-01-01 from a review of other tools, user complaints, and outcome data.

Before the first release:

1. **More employers, in more fields**, searchable by name, with a location filter. People report more interviews from employers' own sites than from job boards.
2. **People and sources.** Record who you know at a company and how you found a job. Referred applicants reach interviews far more often, though part of that is who gets referred.
3. **Add any job** by pasting its link and text, and import a CSV. The text stays after the posting is gone.
4. **A CV score that follows the evidence.** Clean writing has the best evidence behind it. Giving years of experience in place of dates is valid. Length is advice only.
5. **Restore from a backup**, not only make one.

## Later

- A secret made at each start, handed over in the address that JobHelm opens and kept as a `SameSite=Strict` cookie, so that other accounts on the same computer cannot open it.
- The position of each town in the table of places, so that nearby towns and parts of a city are found with the city.
- A browser extension (TypeScript) that fills in application forms from the saved profile, for the user to check and submit.
- More sources, more languages, and signed installers.

Known limits of 0.1.0, to look at next:

- An application without a date that is kept when its import is undone counts as sent in the week of the import.
- Following a feed again opens its old jobs again.
- A description that arrives after a restore can be stored with another job that has the same number.
- The picture of the Jobs page and the picture of the Pipeline show different stages for the same job.
- "We are sorry for the delay" next to an invitation leaves the message to the person.
- The check of facts in AI text misses some invented claims, and the page says that it can.
- Some partly remote jobs are still shown as remote, when the words for it are unusual.
- A person who changed in another window can raise the question which version to keep although nothing differs.
- Joining the locations of a job with very many of them takes time that grows with the square of their number.
- `install.sh` does not handle every unusual setup.
- Small slips in the words and the layout of some pages.
- The comparison with a job can list the person's own trade as not found, when the CV names it in another way.
- "Salesforce" is always taken as the product, also where it is an everyday word for a sales team.
- One word such as "bonus" or "ideally" makes everything in its sentence a nice-to-have.
- A short date that starts with the year, such as 26/03/04, is read as one that starts with the day.
