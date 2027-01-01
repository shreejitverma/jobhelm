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
| SmartRecruiters | [Posting API](https://developers.smartrecruiters.com/docs/posting-api) | Serves postings an employer already made public. The page mentions keys, but public postings answer without one. An unknown employer gets an empty list, not an error. |
| Recruitee | [Careers Site API](https://docs.recruitee.com/reference/authentication-1) | **Public only until 10 February 2027.** After that a token from the employer is required, and reads fail with `SourceError::Refused`. |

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
| LinkedIn, Indeed | They do not allow it. |

## Checking live boards

Tests never use the network.
To check the adapters or the catalog against the real services, run this by hand and seldom:

```sh
cargo run -p jobhelm-sources --example read_boards -- https://boards.greenhouse.io/khanacademy
cargo run -p jobhelm-sources --example read_boards -- catalog
```

The client does not use a system proxy, because a proxy would bypass the check that keeps requests away from private addresses.
