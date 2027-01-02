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
| Your writing is clear and correct | 35 |
| An employer can contact you | 15 |
| Software can read the file | 20 |
| Sections are easy to find | 15 |
| Dates are clear | 10 |
| Private details are left out | 5 |

Writing counts for the most, because it has the best evidence.
The exact weights are a judgment, not a measurement.
Findings marked `info` cost nothing.

## What the evidence says

Each check below is marked with what supports it.

**Strong** means that a large randomised trial supports the advice.

- *Clean writing.* In a trial with nearly half a million people on an online job market, those offered writing help, mostly corrections of spelling and grammar, were 8% more likely to be hired (95% interval: 3% to 13%).
  See [van Inwegen, Munyikwa, and Horton, "Algorithmic Writing Assistance on Jobseekers' Resumes Increases Hires"](https://www.nber.org/papers/w30886), also [free to read](https://arxiv.org/abs/2301.08083).
  The people were new to that market, and the help mattered most to those with the most mistakes.
  The trial tested the help as a whole, so it does not show what each single check is worth.
- *Years in place of dates.* In a trial with 9,022 applications in the UK, CVs that said how many years each job lasted got about 15% more replies than CVs with dates that showed a gap, explained or not, and about 8% more than CVs with dates and no gap.
  See [Kristal, Nicks, Gloor, and Hauser, "Reducing discrimination against job seekers with and without employment gaps"](https://gap.hks.harvard.edu/reducing-discrimination-against-job-seekers-and-without-employment-gaps).
  The trial used one invented applicant in one country, so JobHelm offers this as an option and never asks for it.

**Weak** means only an association in one company's data, which may have another cause.

- *Length.* Huntr found no clear link between the length of a CV and interviews: the direction changed from one quarter to the next.
- *Share of the job's keywords.* Huntr's users showed a third of them on average, and got the most interviews at 40 to 59% (6.3%, against 5.8% overall).
  A higher share did not do better.
- *Kinds of error.* In the writing trial's data, people with more errors in capital letters were hired less often.
  This part was not randomised.

See [Huntr, "Job search trends, Q2 2026"](https://huntr.co/research/job-search-trends-q2-2026), which counts interviews that its own users reported.

**Judgment** means common advice and our own reasoning.
We know of no good trial for these checks.

### Your writing is clear and correct

| Check | Severity | Most points | Evidence | Reports |
|---|---|---|---|---|
| `too_little_text` | high | 35 | judgment | Fewer than 50 words, so there is almost nothing to read. |
| `spelling` | high | 14 | strong | A word is certainly misspelled: 5 points for the first, and 3 for each more. |
| `grammar` | medium | 8 | strong | A small grammar slip, such as 'could of' or 'more then 80': 3 points for the first, and 2 for each more. |
| `check_words` | medium | 6 | strong | A word is one slip away from an everyday word, and could also be a name or a term: 2 points each. |
| `capitals` | low | 2 | weak | Most points start with a capital letter, and a few do not. |
| `repeated_word` | low | 2 | strong | The same small word appears twice in a row. |
| `few_results` | medium | 6 | judgment | At least 4 points about work, and fewer than 1 in 4 shows a number or a result. |
| `long_paragraphs` | medium | 3 | judgment | A paragraph has more than 90 words. |
| `weak_openings` | low | 3 | judgment | Two or more points open with words such as 'responsible for'. |
| `long_points` | low | 1 | judgment | A bullet point has more than 50 words. |
| `repeated_openings` | low | 1 | judgment | Four or more points, and a third of them all, start with the same word. |
| `short` | info | 0 | weak | Fewer than 150 words. |
| `long` | info | 0 | weak | Longer than usual for the years of work. |
| `job_terms_missing` | info | 0 | weak | JobHelm found fewer than 1 in 5 of the words the job text asks for. |
| `job_text_unclear` | info | 0 | judgment | No skills or qualifications were found in the job text. |

### An employer can contact you

| Check | Severity | Most points | Evidence | Reports |
|---|---|---|---|---|
| `email_missing` | high | 10 | judgment | No email address in the text. |
| `email_unreadable` | high | 10 | judgment | An email address is there, but broken by spaces or written in words. |
| `phone_missing` | medium | 5 | judgment | No phone number in the text. |
| `contact_in_header` | medium | 5 | judgment | The email address or phone number is only in the page header or footer. |

### Software can read the file

| Check | Severity | Most points | Evidence | Reports |
|---|---|---|---|---|
| `picture_of_text` | high | 15 | judgment | A page is mostly a picture, with almost no text. |
| `unreadable_characters` | high | 12 | judgment | More than 1 in 200 characters cannot be read. |
| `columns` | medium | 6 | judgment | Text stands side by side in columns. |
| `text_boxes` | medium | 6 | judgment | Text is inside text boxes. |
| `tables` | medium | 5 | judgment | At least 15 percent of the text is inside tables. |
| `spaced_letters` | medium | 5 | judgment | A heading has a space between every letter. |
| `file_format` | info | 0 | judgment | The file is plain text or Markdown. |

### Sections are easy to find

| Check | Severity | Most points | Evidence | Reports |
|---|---|---|---|---|
| `headings_missing` | high | 15 | judgment | No section heading that software would recognise. |
| `experience_heading_missing` | high | 8 | judgment | There are dated entries, but no heading for experience, volunteering, projects, or education. |
| `heading_spelling` | medium | 4 | strong | A section heading seems to be misspelled. |
| `education_heading_missing` | low | 2 | judgment | No heading for education, qualifications, or training. |
| `skills_heading_missing` | low | 2 | judgment | No heading for skills, in a CV without publications. |
| `language_not_checked` | info | 0 | judgment | The CV is not in English, so headings and wording were not checked. |

### Dates are clear

| Check | Severity | Most points | Evidence | Reports |
|---|---|---|---|---|
| `dates_missing` | high | 8 | judgment | No job says when it was or how long it lasted, or the whole CV has neither. |
| `date_unclear` | medium | 4 | judgment | A date such as 03/04/2021, which means different days in different countries. |
| `dates_backwards` | medium | 4 | judgment | An end date is before its start date. |
| `dates_mixed` | low | 2 | judgment | Some date ranges name the month, and others use numbers. |
| `date_short_year` | low | 2 | judgment | A year has only two digits. |
| `years_option` | info | 0 | strong | A year or more lies between two jobs, so writing how long each job lasted is offered as an option. |

### Private details are left out

| Check | Severity | Most points | Evidence | Reports |
|---|---|---|---|---|
| `id_number` | high | 5 | judgment | A national identity, tax, social security, or passport number. |
| `birth_date` | medium | 3 | judgment | A date of birth or an age. |
| `marital_status` | medium | 2 | judgment | Marital status. |
| `personal_traits` | medium | 2 | judgment | Gender, religion, ethnicity, height, or weight. |
| `photo` | low | 2 | judgment | A picture near the top that could be a photo of the person. |

## Spelling and grammar

A false alarm is worse than a miss, so JobHelm is careful about what it questions.

- A word is called misspelled only when it is on a short list of misspellings that are never right.
- Misspellings that are also surnames, such as "teh", are only asked about.
  So is "calender", and not at all next to words of its trade: a calender operator runs a machine.
  The list was compared with surnames from the US census and given names from the US census and France.
- A word with a capital at the top of the CV, or next to the contact details, is taken as a name.
- The person's word is final: a word they accept is never mentioned again.
- Any other unknown word is only asked about, as "check this word", and only when it is one slip away from an everyday word.
  Words with capitals, words in lists of skills, parts of links, words used three times or more, and lines in another language are left alone.
- American, British, Canadian, and Australian spellings are all right, even mixed.
- Grammar is a short list of slips that are never right, such as "could of" and "more then 80".
  "A" and "an", and "I" with a wrong verb, are not checked: "Hepatitis A infections" and "Phase I is" are right, and nothing short tells them apart.

Measured on 2027-01-01, on text kept apart while the rules were written (one rule, about lines in another language, and one word were added after seeing it):

| Text | Words | False alarms | Real slips found |
|---|---|---|---|
| Work tasks from O*NET, about 900 jobs (American) | 126,986 | 2 | 0 |
| Job profiles from the UK's National Careers Service | 35,009 | 0 | 4 |
| Job adverts in English, some with parts in French or Dutch | 245,904 | about 14: 9 foreign words and 5 company names | 2 or 3 |

For a CV of 500 words, that is a false alarm in fewer than 1 in 100 CVs on the first two kinds of text, and in about 1 in 30 on the adverts.
The 11 good sample CVs have none.
With one random slip put into each of 9,116 lines, in a word of six letters or more, it found 88%, and named the right word for 97% of those.
Products written without their capital can be questioned, though the common ones are known.
It does not question words of five letters or fewer, a right word in the wrong place ("form" for "from"), or most grammar.
Some rules were made more careful afterwards, and the figures are from before that.

The word list has 224,000 words and adds 345 KB to the program.
It comes from the English Speller Database by Kevin Atkinson, under the license in `crates/cv/data/COPYRIGHT-ESDB.txt`, which must be shipped with the program.
`crates/cv/data/make_words.py` makes it again.

## Dates and gaps

A job may have dates, or how long it lasted, such as "2 years".
JobHelm treats both as complete.
When a year or more lies between two jobs, it mentions the second way as an option, and takes no points.
Study, volunteering, and a break that is written down all fill the time.
Time between study and a first job is not mentioned.

## With a job text

A job text never changes the score.
JobHelm lists the skills, tools, and qualifications the text asks for, and says which of those words it found in the CV, with the line, and which it did not find.
That is about words, and never says that the person has or lacks something.
A list with noise in it makes people doubt themselves, so a term has to earn its place.

- **Clear** terms are in JobHelm's own list of about 1,100 skills, tools, and qualifications (`crates/cv/src/terms.txt`), in a part of the text about the work.
  Only these count for the share that is shown, and only these are listed as not found.
  What a sentence plainly says is "not required" or "not needed", or that the employer will train or pay for, is left out.
  Only the part of the sentence around the term counts, and in doubt the term is asked about.
  MA, MS, BA, BS, and MD ask for a degree only when the word "degree" is next to them, or when they have dots, because "Cambridge, MA" is a place.
- **Possible** terms are broad words such as "leadership", abbreviations, and phrases after words such as "experience with".
  They are shown as a question.
- Everything about the employer, its products, other teams, pay, benefits, places, time zones, and the law is left out.

What the text stresses most comes first: requirements before the rest, and what is named often before what is named once.
Plurals, hyphens, and accents do not matter, and one of several choices ("Java or C#") is enough.
That holds too when the text names one of them elsewhere, unless it asks for that one by itself.
There are three answers.
A term was found only when the CV shows it clearly.
It was not found only when nothing there could be it: no form of its words, in any capitals or order.
When the CV names any degree, licence, certificate, or professional status, another qualification is asked about, and never listed as not found.
Everything between is asked about, as a possible term:

- another form of the same thing, such as HGV Class 2 for HGV Class 1;
- short letters that often mean something else, such as AR, IV, MA, MD, BA, and BS, even in "BA History" (with dots, as in B.A., they count);
- an abbreviation that is written without its capitals, such as "act" for ACT;
- a qualification outside a section for education or certificates, unless it is where a job title or a sentence starts, or after words such as "I hold a" ("Assisted registered nurses" is about others);
- a qualification on a line with a word such as "provisional", "in progress", "expected", or "candidate", and study with a date that is still to come or goes on until now;
- a broad word such as "leadership" outside the skills section;
- the same words in another form, such as "planned lessons" for lesson planning, a carpenter for carpentry, or MySQL for SQL;
- the subject of a degree, when the CV names any qualification or university;
- a kind of tool and a product of that kind, such as CRM and Salesforce, in both directions;
- a language that is not in a section for languages, in a line of nothing but languages, or next to a word such as "fluent" ("Spanish-speaking customers" are not the person);
- a tool that is also in the person's name at the top or in a page header.

A heading, such as "Education" or "Work History", shows nothing.
"C" and "R" count as languages only where they can be: not in "grade C or above", "C-suite", or "Anna R. Lopez".

The goal is not 100%.
A third to a half is common, and the advice is always the same: if you have it, show it, and if you do not, leave it out.

### A narrower thing shows a general one, and never the other way round

An MBA shows a master's degree.
A master's degree does not show an MBA, and neither does an MSc.
TIG welding shows welding, and not MIG welding.
So JobHelm never says that someone has a qualification their CV does not show, and asks about the narrower thing instead.
The same rule (`FoundTerm::shows` in `crates/cv/src/terms.rs`) checks what an AI writes, so that "machining" in a CV cannot become "CNC machining" without a warning.

### How good the list is

Measured on 2027-01-01 on real postings in 20 kinds of work, read from public boards: 70 to build it, and 60 from other employers kept unseen until it was finished.
An AI agent labelled what each unseen posting asks for, before the results existed.
Another judged the terms of the old and the new version, mixed and without knowing which was which.

| On the 60 unseen postings | Before | Now |
|---|---|---|
| Required and preferred terms that are right | 82% | 92% |
| of these, clear terms | | 97% |
| Possible terms that are right | | 84% |
| Most important required and preferred terms that are found | 63% | 56% |

Counting only terms that the first agent had listed, the first line is 72% before and 85% now.
The labels are by AI agents and not by people, and the postings are mostly American and from larger employers.
Mistakes that the judge and later reviews found were corrected afterwards, and the figures are from before that.

The list is not complete, and it says so by showing what it found and not what the job needs.

## Reading the file

What the person wrote stays as it is, since the text is saved and can be sent to an AI.

- In Markdown, only marks in matching pairs are taken away, so "Maths (A*)", "5* hotel", and "C#" keep their signs.
- The joiners that Persian, Hindi, and some emoji need are kept.
- In a PDF, raised endings as in "18th" stay with their word.
  A raised digit after a digit is written as one ("2022¹"), so that the number does not change.
- Hebrew and Arabic in a PDF are put back in reading order, with the numbers and Latin names inside them.
- Words split at line ends are joined again only in files from TeX programs, including XeLaTeX.
- A PDF is refused as too large when the drawing program of one page, or of one form on it, unpacks to more than 4 MB, all forms to more than 32 MB, or one instruction shows more than 20,000 letters.
  This is checked before anything is drawn, so a small file cannot fill the memory.

## Fairness

Tests change the name, the country of education, and add an explained career break, and check that the score and the findings stay the same.

## Limits

- Headings and wording are checked in English only.
  A CV in another language still gets the other checks, and the review says so.
  A CV counts as English when at least half of its longer words are in the word list. The English samples have 93% or more, and short samples in 15 other languages have under 10%.
- "Present" counts as the end of the current year.
  It only affects when a CV is called long.
  The first and the last month of a job both count, so January 2015 to December 2019 is five years.
- The order of a mixed line of Hebrew or Arabic and Latin text cannot always be known from a PDF.
  A file with letters from a font that does not name them still loses those letters, and the review says so.
- Columns are judged from where words stand on the page, so an unusual layout can be missed.
- A picture near the top is reported by its size and shape. JobHelm does not look at what it shows.
- The time since the last job ended is not looked at.
