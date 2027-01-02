<p align="center"><img src="web/public/favicon.svg" width="72" alt=""></p>

<h1 align="center">JobHelm</h1>

<p align="center"><strong>Your whole job search in one free app.</strong><br>
Find roles, check your CV, catch employer replies, and always know what to do next.</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#what-it-does">What it does</a> ·
  <a href="#your-privacy">Your privacy</a> ·
  <a href="#questions">Questions</a>
</p>

![The Today page, showing emails waiting for a decision, actions that are due, and new jobs](docs/images/today.png)

Looking for work is a lot to keep in your head: tabs, versions of your CV, emails, and who you still need to chase.
JobHelm keeps it all in one place, on your own computer.

It works for any job and any level, from a first placement to a senior move.
It is free, with no account, no ads, and no subscription.

## What it does

- **Finds jobs.** Search more than 25,000 employers by name and follow the ones you care about. JobHelm reads their public job pages and shows what is new.
- **Checks your CV.** Get a score with clear reasons and fixes, and see what a job asks for that your CV does not mention yet.
- **Keeps any job.** Paste a link or the text of a job from anywhere, and it stays after the posting is gone. Bring your own spreadsheet along, too.
- **Tracks every application.** Move each one from saved to offer, with notes and a next step, so nothing is forgotten.
- **Remembers who you know.** Note the people who could help, and JobHelm reminds you when you apply where they work.
- **Catches employer replies.** Connect your email, and JobHelm spots interviews, tests, offers, and rejections. It suggests an update, and you approve it.
- **Shows how it is going.** See your response rate, where applications stall, and which ones have gone quiet.
- **Helps with writing, if you want.** Connect an AI service, or a free model on your own computer, to improve your CV or draft a cover letter. It marks facts that it does not find in your CV. It can miss some, so check every sentence before you use it.

| Pipeline | CV check |
|---|---|
| ![Applications on a board from saved to offer](docs/images/pipeline.png) | ![A CV score with its reasons and fixes](docs/images/cv.png) |

## Install

**Mac and Linux.** Open Terminal, paste this line, and press Enter:

```sh
curl -fsSL https://raw.githubusercontent.com/shreejitverma/jobhelm/main/install.sh | sh
```

It goes into `~/.local/bin`.
To get a newer version later, quit JobHelm in its Settings and run the same line again.
To choose another folder, put `JOBHELM_BIN=/your/folder` before `sh`. To choose a version, put `JOBHELM_VERSION=v0.1.0` there.

**Windows.** Download `jobhelm-windows-x64.zip` from the [latest release](https://github.com/shreejitverma/jobhelm/releases/latest), unzip it, and open `jobhelm.exe`.
Windows may warn that it does not know the app, because it is new and not yet signed.
Choose **More info**, then **Run anyway**.

Then open JobHelm from your apps, or type `jobhelm`.
It opens in your browser, and a short setup guides you.
On Windows, open `jobhelm.exe` where you unzipped it; `jobhelm.exe shortcut` adds it to the Start menu.
To get a newer version on Windows, quit JobHelm, download the new zip, and replace `jobhelm.exe`.
To stop it, choose **Quit JobHelm** in Settings.

If JobHelm ever says that the file with your data is damaged, go back to a backup with `jobhelm restore FILE`.
The message has the exact line to type.
The damaged file is kept, and nothing is deleted.

This is the first release.
It has been tested on all three systems, but few people have used it yet, so please [say what goes wrong](https://github.com/shreejitverma/jobhelm/issues).

<details>
<summary>Build it yourself</summary>

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 22 or newer.

```sh
git clone https://github.com/shreejitverma/jobhelm.git
cd jobhelm
npm --prefix web ci && npm --prefix web run build
cargo install --locked --path crates/app
```

</details>

## Your privacy

- Everything you enter stays on your computer. Your job search is in one file, and your browser remembers the kind of work you want.
- While JobHelm runs, anyone with an account on the same computer can open it, and read and change what is in it. On a shared computer, quit it when you are done. Other computers cannot reach it.
- JobHelm has no server, and it sends no usage data to anyone.
- It contacts only the job pages you follow or give it a link to, your own email provider, and an AI service if you connect one.
- Email access is read-only. JobHelm never sends, deletes, or marks anything as read, and it downloads the text only of messages that look like job mail or come from an employer you track.
- Passwords and AI keys are kept in your computer's own password store, and go only to the service you entered them for. A backup never contains them.
- **It never applies for you, and never changes an application from an email without asking.**

## Questions

**Does it apply to jobs automatically?**
No, and that is on purpose.
Each application tends to do worse when people send many at once, and automatic applying can break the rules of job sites.
JobHelm helps you prepare each one well, and you send it.
A browser extension that fills in forms for you to check is planned.

**Do I need AI?**
No. Finding jobs, checking your CV, reading replies, and tracking all work without it.

**Can I add any employer?**
Search for it by name in Settings, or paste the link to its careers page.
It works when the employer uses Greenhouse, Lever, Ashby, Workable, SmartRecruiters, or Teamtailor, which many do.
For any other, paste the text of the job.

**What about LinkedIn and Indeed?**
They do not allow apps to collect their jobs, so JobHelm does not.
You can still paste a job you found there, and track it.

**Which email works?**
Gmail, iCloud, Yahoo, Fastmail, and most others that offer app passwords.
Outlook.com and Hotmail do not, so they are not supported yet.

**How good is the CV score?**
It is JobHelm's own guide, based on [checks you can read](docs/CV_CHECKS.md).
Treat it as advice, not a prediction.
You may have read that software rejects 75% of CVs before anyone sees them; we found no reliable source for that.

## Help make it better

If something is confusing or wrong, please [open an issue](https://github.com/shreejitverma/jobhelm/issues).
You do not need to be technical: saying where you got stuck helps.
Please leave out personal details.

Want to write code? Start with [CONTRIBUTING.md](CONTRIBUTING.md).
If JobHelm helps you, a star helps other job seekers find it.

## License

[MIT](LICENSE). Free to use, change, and share.
The employer list and place names come from open data, with [credits here](docs/THIRD_PARTY.md).
Made by [Shreejit Verma](https://www.shreejitverma.com).
