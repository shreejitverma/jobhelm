# jobhelm-sources

Reads public job boards into `Posting`s.
Every source below was checked on 1 January 2027.
Check its terms again before changing how it is used.

## Employer boards

One board per employer, and a read is `complete` when all of it was read and understood.

| Source | Documentation | What the provider says |
|---|---|---|
| Greenhouse | [Job Board API](https://docs.greenhouse.io/job-board.html) | Reading needs no key. |
| Lever | [Postings API](https://github.com/lever/postings-api) | Published postings are "publicly viewable" and "may be scraped by third parties". Reading needs no key. |
| Ashby | [Public Job Posting API](https://developers.ashbyhq.com/docs/public-job-posting-api) | Meant for showing an employer's jobs elsewhere. No terms or limits are stated. |
| Workable | [Careers page API](https://help.workable.com/hc/en-us/articles/115012771647) | Public jobs need no key. Limits are not stated, but asking for boards that do not exist leads to a block, which lasted at least 25 minutes when we met it. |
| SmartRecruiters | [Posting API](https://developers.smartrecruiters.com/docs/posting-api) | Serves postings an employer already made public. The page mentions keys, but public postings answer without one. An unknown employer gets an empty list, so an empty board is checked against the documented `/departments`: a 404 there means there is no such employer, and anything else is reported as `SourceError::NoJobsListed`, never as a complete read. A closed job keeps its page with `"active": false`, which `description` reports as `SourceError::JobClosed`. |
| Teamtailor | [RSS feed guide](https://support.teamtailor.com/en/articles/11171756-rss-feed-how-to-guide) | Every career site has a feed at `/jobs.rss` for sharing jobs "elsewhere, such as other promotion channels", and "all of the data is publicly available". No key is needed. |
| Recruitee | [Careers Site API](https://docs.recruitee.com/reference/authentication-1) | **Public only until 10 February 2027.** After that a token from the employer is required, and reads fail with `SourceError::Refused`. |

Lever, SmartRecruiters, and Teamtailor give their lists in pages by position.
Each page starts at the last posting of the page before, so a list that moves during the read is noticed, and the read is not `complete`.

When a service says how long to wait, `SourceError::retry_after` has that time, at most 24 hours.

## Feeds

A feed holds recent jobs from many employers.
A job that leaves a feed may still be open, so a feed is never `complete`.

| Source | Documentation | Conditions |
|---|---|---|
| Remotive | [Remote jobs API](https://github.com/remotive-com/remote-jobs-api) | Name Remotive as the source and link to the posting there. At most 4 reads a day. No passing jobs on to other job sites, and no collecting of email addresses with them. The public feed is a small sample, 24 hours late. |
| Arbeitnow | [Job board API](https://www.arbeitnow.com/blog/job-board-api), [terms](https://www.arbeitnow.com/terms) | Free for non-commercial use; a link back is asked for. |
| Jobicy | [Jobs API](https://jobicy.com/jobs-rss-feed), [terms, section 4.7](https://jobicy.com/terms-and-conditions) | Storing, processing, and showing the data is allowed. Credit Jobicy and keep its links. Holds the last 7 days. |

The website terms of Remotive and Arbeitnow also carry general clauses against automated access or copying.
Their API pages grant this use separately, and JobHelm relies on that grant.

## Left out

| Source | Why |
|---|---|
| The Muse | Its public API answers 404, and its developer pages now lead to its "About" page. |
| Himalayas | [Allowed](https://himalayas.app/api), but it gives 20 jobs a page, which is thousands of requests for one read. |
| Workday | Its [terms](https://www.workday.com/en-us/legal/site-terms.html) forbid applications that interact with its sites without written consent, and its APIs without a separate agreement. |
| Personio | Every customer can publish an [XML feed](https://developer.personio.de/docs/retrieving-open-job-positions) that needs no key, but the documentation speaks to the customers themselves and says nothing about others reading it. Ask Personio before adding it. |
| LinkedIn, Indeed | They do not allow it. |

## Employer directory and places

`search_directory` finds boards by employer name among about 25,000, and `place_of` reads job locations.
Both use tables embedded in this crate; `docs/THIRD_PARTY.md` has their credits, licenses, and how to rebuild them.
The names in the directory come from a registry that anyone can add to, so treat them as plain text.
A board in it may have closed: reading it then fails with `SourceError::NotFound`.
Of 100 boards picked at random and read on 1 January 2027, 91 had jobs, 7 had none at the time, and 2 were gone.

`catalog` is a short starter list across many professions and countries.
Each entry was read live before it was added.

## Checking live boards

Tests never use the network.
To check the adapters or the catalog against the real services, run this by hand and seldom:

```sh
cargo run -p jobhelm-sources --example read_boards -- https://boards.greenhouse.io/khanacademy
cargo run -p jobhelm-sources --example read_boards -- catalog
cargo run -p jobhelm-sources --example read_boards -- pace 7 greenhouse:khanacademy lever:ro
```

The client does not use a system proxy, because a proxy would bypass the check that keeps requests away from private addresses.
