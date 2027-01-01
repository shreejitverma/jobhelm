# How JobHelm checks a CV

The score is JobHelm's own guide.
It shows how clear and easy to read a CV is, not how good the person is at their job.
Employers use different systems and people, so no score can promise an interview.

The checks are fixed rules in `crates/cv`.
They need no AI and no network, and the same CV always gets the same result.

## The score

Each group starts with its full points, and each finding takes some away.
A group never goes below zero.
The score is the sum of what the groups keep, from 0 to 100.
Every finding shows the points it cost, so 100 less all of them is the score.

| Group | Points |
|---|---|
| An employer can contact you | 15 |
| Software can read the file | 20 |
| Sections are easy to find | 20 |
| Dates are clear | 15 |
| Your points show what you did | 15 |
| The length suits your experience | 10 |
| Private details are left out | 5 |

The weights are a judgment, not a measurement: first being able to reach the person and read the file, then finding each part, then how it is written.
Findings marked `info` cost nothing.

### An employer can contact you

| Check | Severity | Points | Reports |
|---|---|---|---|
| `email_missing` | high | 10 | No email address in the text. |
| `email_unreadable` | high | 10 | An email address is there, but broken by spaces or written in words. |
| `phone_missing` | medium | 5 | No phone number in the text. |
| `contact_in_header` | medium | 5 | The email address or phone number is only in the page header or footer. |

### Software can read the file

| Check | Severity | Points | Reports |
|---|---|---|---|
| `picture_of_text` | high | 15 | A page is mostly a picture, with almost no text. |
| `unreadable_characters` | high | 12 | More than 1 in 200 characters cannot be read. |
| `columns` | medium | 6 | Text stands side by side in columns. |
| `text_boxes` | medium | 6 | Text is inside text boxes. |
| `tables` | medium | 5 | At least 15 percent of the text is inside tables. |
| `spaced_letters` | medium | 5 | A heading has a space between every letter. |
| `file_format` | info | 0 | The file is plain text or Markdown. |

### Sections are easy to find

| Check | Severity | Points | Reports |
|---|---|---|---|
| `headings_missing` | high | 20 | No section heading that software would recognise. |
| `experience_heading_missing` | high | 10 | There are dated entries, but no heading for experience, volunteering, projects, or education. |
| `education_heading_missing` | low | 3 | No heading for education, qualifications, or training. |
| `skills_heading_missing` | low | 3 | No heading for skills, in a CV without publications. |
| `heading_spelling` | medium | 4 | A section heading seems to be misspelled. |
| `language_not_checked` | info | 0 | The CV is not in English, so headings and wording were not checked. |

### Dates are clear

| Check | Severity | Points | Reports |
|---|---|---|---|
| `dates_missing` | high | 10 | No year in the experience section, or none in the whole CV. |
| `date_unclear` | medium | 5 | A date such as 03/04/2021, which means different days in different countries. |
| `dates_backwards` | medium | 5 | An end date is before its start date. |
| `dates_mixed` | low | 4 | Some date ranges name the month, and others use numbers. |
| `date_short_year` | low | 3 | A year has only two digits. |

### Your points show what you did

| Check | Severity | Points | Reports |
|---|---|---|---|
| `too_little_text` | high | 15 | Fewer than 50 words, so the writing cannot be judged. |
| `few_results` | medium | 5 | At least 4 points about work, and fewer than 1 in 4 shows a number or a result. |
| `long_paragraphs` | medium | 4 | A paragraph has more than 90 words. |
| `weak_openings` | low | 4 | Two or more points open with words such as 'responsible for'. |
| `spelling` | medium | 3 | A common word is misspelled. |
| `long_points` | low | 2 | A bullet point has more than 50 words. |
| `repeated_openings` | low | 2 | Four or more points, and a third of them all, start with the same word. |
| `repeated_word` | low | 1 | The same small word appears twice in a row. |
| `job_terms_missing` | info | 0 | The job text asks for things the CV does not mention. |
| `job_text_unclear` | info | 0 | No skills or qualifications were found in the job text. |

### The length suits your experience

| Check | Severity | Points | Reports |
|---|---|---|---|
| `very_short` | medium | 10 | Fewer than 80 words. |
| `short` | low | 4 | Fewer than 150 words, with 3 or more years of work. |
| `very_long` | medium | 8 | Far longer than usual for the years of work. |
| `long` | low | 4 | Longer than usual for the years of work. |

### Private details are left out

| Check | Severity | Points | Reports |
|---|---|---|---|
| `id_number` | high | 5 | A national identity, tax, social security, or passport number. |
| `birth_date` | medium | 3 | A date of birth or an age. |
| `marital_status` | medium | 2 | Marital status. |
| `personal_traits` | medium | 2 | Gender, religion, ethnicity, height, or weight. |
| `photo` | low | 2 | A picture near the top that could be a photo of the person. |

## With a job text

A job text never changes the score.
JobHelm lists the skills, tools, and qualifications the text names, as required, preferred, or only mentioned, and shows which ones the CV has.
It knows a few hundred terms from many professions with their usual short forms (`crates/cv/src/terms.txt`), and picks up others after phrases such as "experience with".
Plurals, hyphens, and accents do not matter, and one of several choices ("Java or C#") is enough.
Lines about pay and benefits are left out.

The advice is always the same: if you have it, show it, and if you do not, leave it out.

## Limits

- Headings and wording are checked in English only.
  A CV in another language still gets the other checks, and the review says so.
- "Present" counts as the end of 2026, because the review does not read the clock.
  It only affects how long a CV may be.
- Columns are judged from where words stand on the page, so an unusual layout can be missed.
- A picture near the top is reported by its size and shape. JobHelm does not look at what it shows.
- Gaps between jobs are not reported.
