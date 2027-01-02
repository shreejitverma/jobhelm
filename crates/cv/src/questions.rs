//! Questions that help a person remember what they did well, by kind of work.
//!
//! Many people find it hard to name their achievements. Each question asks for one thing, and
//! each `starter` shows the shape of a good answer with the facts left open in square brackets.
//! Nothing here suggests a fact.

use serde::Serialize;
use ts_rs::TS;

/// A kind of work, by what the days are like rather than by industry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum CvWorkKind {
    /// Looking after people.
    Care,
    /// Helping people learn.
    Teaching,
    /// Building, fixing, making, growing, moving, and driving.
    Trades,
    /// Serving customers and guests.
    Service,
    /// Running an office, money, or records.
    Office,
    /// Software, engineering, data, and science.
    Technical,
    /// Design, writing, music, film, and crafts.
    Creative,
    /// Leading people or a business.
    Management,
    /// No paid work yet, or none for a long time.
    FirstJob,
}

/// One question, with a way to start the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvQuestion {
    /// What to think back to.
    pub ask: &'static str,
    /// The start of a CV point, with `[facts]` for the person to fill in or delete.
    pub starter: &'static str,
}

/// The questions for one kind of work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvQuestionSet {
    /// The kind of work.
    pub kind: CvWorkKind,
    /// Its name, in plain words.
    pub label: &'static str,
    /// A few jobs it covers.
    pub jobs: &'static str,
    /// The questions, easiest first.
    pub questions: &'static [CvQuestion],
}

/// Questions for every kind of work. People may use more than one set.
#[must_use]
pub const fn questions() -> &'static [CvQuestionSet] {
    QUESTIONS
}

const fn q(ask: &'static str, starter: &'static str) -> CvQuestion {
    CvQuestion { ask, starter }
}

const QUESTIONS: &[CvQuestionSet] = &[
    CvQuestionSet {
        kind: CvWorkKind::Care,
        label: "Care and health",
        jobs: "Nurse, carer, support worker, dental nurse, childminder",
        questions: &[
            q(
                "How many people did you look after in a usual shift or day?",
                "Cared for [number] people a [shift or day], with [their main needs].",
            ),
            q(
                "Which tasks were you trusted to do on your own?",
                "Trusted to [task] without supervision.",
            ),
            q(
                "When did you notice that something was wrong before others did?",
                "Noticed [what changed] early and [what you did], so that [what happened next].",
            ),
            q(
                "Who did you train, mentor, or show around?",
                "Trained [number] [new staff or students] in [skill].",
            ),
            q(
                "What did you change that made a shift safer or calmer?",
                "Started [change], which [what got better].",
            ),
            q(
                "What did a patient, a family, or a colleague thank you for?",
                "Thanked by [who] for [what you did].",
            ),
            q(
                "How did you help someone do more for themselves?",
                "Helped [who] to [what they can do now].",
            ),
            q(
                "Which records, checks, or equipment were you responsible for?",
                "Kept [records or equipment] complete and ready for [what it was for].",
            ),
        ],
    },
    CvQuestionSet {
        kind: CvWorkKind::Teaching,
        label: "Teaching and training",
        jobs: "Teacher, teaching assistant, tutor, trainer, coach",
        questions: &[
            q(
                "Who did you teach, and how many at a time?",
                "Taught [subject] to [number] [age or level].",
            ),
            q(
                "What could your learners do at the end that they could not do before?",
                "Helped [who] to [new skill] in [time].",
            ),
            q(
                "Did results, attendance, or behaviour get better? How do you know?",
                "Raised [what] from [before] to [after].",
            ),
            q(
                "Who needed something different from you, and what did you do?",
                "Adapted [lesson or material] for [need], so that [what happened].",
            ),
            q(
                "What did you make that others now use?",
                "Wrote [plan or material] that [who] now use.",
            ),
            q(
                "Which club, trip, or event did you run?",
                "Ran [event] for [number] [who].",
            ),
            q(
                "How did you bring parents, carers, or managers in?",
                "Met [who] [how often] to [purpose].",
            ),
            q(
                "Which colleagues did you support or train?",
                "Supported [number] colleagues with [what].",
            ),
        ],
    },
    CvQuestionSet {
        kind: CvWorkKind::Trades,
        label: "Trades, making, and driving",
        jobs: "Electrician, builder, mechanic, factory worker, driver, farmer",
        questions: &[
            q(
                "What did you build, fix, make, or move in a usual week?",
                "[Built, fixed, or delivered] [number] [what] a week.",
            ),
            q(
                "What is the biggest or hardest job you finished?",
                "Completed [job], [size or difficulty], in [time].",
            ),
            q(
                "Which tickets, licences, machines, or tools can you use?",
                "Work with [machine or tool], with [ticket or licence].",
            ),
            q(
                "Which fault did you find that others could not?",
                "Traced [fault] to [cause] and [how you fixed it].",
            ),
            q(
                "How long did you work without an accident, a fault, or a job sent back?",
                "[Time] without [accident, damage, or return].",
            ),
            q(
                "When did you save time, material, or fuel?",
                "Cut [time or waste] by [how much] by [what you did].",
            ),
            q(
                "Who did you teach on the job?",
                "Trained [number] [apprentices or new starters], who now [what they do].",
            ),
            q(
                "Which customers asked for you again?",
                "Asked back by [who] for [work].",
            ),
        ],
    },
    CvQuestionSet {
        kind: CvWorkKind::Service,
        label: "Shops, food, and guests",
        jobs: "Shop assistant, waiter, chef, barista, receptionist, cleaner, guard",
        questions: &[
            q(
                "How many people did you serve on a busy day?",
                "Served up to [number] [customers or guests] a [shift or day].",
            ),
            q(
                "What were you trusted with: keys, cash, opening, closing, orders?",
                "Trusted to [open, close, or cash up] [how often].",
            ),
            q(
                "When did you turn an unhappy customer into a happy one?",
                "Solved [problem] for [who], who [what they did next].",
            ),
            q(
                "What did you do that sold more, wasted less, or saved time?",
                "Changed [what], which [sold more or cut waste] by [how much].",
            ),
            q(
                "Which dishes, products, or areas were yours?",
                "Ran [section, product, or area] for [size of place].",
            ),
            q(
                "Who did you show the ropes?",
                "Trained [number] new starters in [what].",
            ),
            q(
                "When was it very busy or short of staff, and how did you cope?",
                "Kept [what] going with [number] staff during [when].",
            ),
            q(
                "Which checks or standards did you meet?",
                "Kept [area] ready for [inspection or standard], with [result].",
            ),
        ],
    },
    CvQuestionSet {
        kind: CvWorkKind::Office,
        label: "Office, money, and law",
        jobs: "Administrator, accountant, paralegal, HR officer, call handler",
        questions: &[
            q(
                "What did you handle each day or month, and how much of it?",
                "Handled [number] [calls, invoices, or cases] a [day or month].",
            ),
            q(
                "Who relied on your work?",
                "Supported [number] [managers, teams, or clients] with [what].",
            ),
            q(
                "Which mistake did you find, or stop from happening again?",
                "Found [error] and [how you fixed it], which saved [what].",
            ),
            q(
                "What did you make quicker or simpler?",
                "Cut [task] from [time before] to [time after] by [what you did].",
            ),
            q(
                "Which deadline, audit, or event did you deliver?",
                "Prepared [what] for [deadline or audit], on time and [result].",
            ),
            q(
                "Which programs do you know well enough to help others?",
                "Use [program] daily, and showed [who] how to [task].",
            ),
            q(
                "What did you set up that is still in use?",
                "Set up [system or file], still used by [who].",
            ),
            q(
                "When did you deal with something private or difficult?",
                "Trusted with [kind of matter] for [who].",
            ),
        ],
    },
    CvQuestionSet {
        kind: CvWorkKind::Technical,
        label: "Technology and science",
        jobs: "Developer, engineer, analyst, technician, researcher",
        questions: &[
            q(
                "What did you build or run, and who uses it?",
                "Built [what] with [tools], used by [who or how many].",
            ),
            q(
                "What got faster, cheaper, safer, or more reliable because of you?",
                "Cut [measure] from [before] to [after] by [what you did].",
            ),
            q(
                "Which hard problem did you get to the bottom of?",
                "Found that [cause] led to [problem], and fixed it by [how].",
            ),
            q(
                "Which decision was yours, and what did you weigh up?",
                "Chose [option] over [other] because [reason], which [result].",
            ),
            q(
                "What did you measure, test, or prove?",
                "Tested [what] on [size of sample or system] and showed [finding].",
            ),
            q(
                "What went wrong, and what did you change so it would not happen again?",
                "After [failure], added [check or change], and [what happened since].",
            ),
            q(
                "Whose work did you review, or who did you help to learn?",
                "Mentored [number] [who] in [what].",
            ),
            q(
                "What did you explain to people outside your field?",
                "Explained [topic] to [who], who then [decision or action].",
            ),
        ],
    },
    CvQuestionSet {
        kind: CvWorkKind::Creative,
        label: "Creative work",
        jobs: "Designer, writer, photographer, musician, maker, video editor",
        questions: &[
            q(
                "What did you make, and who was it for?",
                "Created [what] for [client or audience].",
            ),
            q(
                "Where was it shown, printed, performed, or sold?",
                "Work [shown, published, or performed] at [where].",
            ),
            q(
                "How many people saw, read, or bought it?",
                "Reached [number] [readers, viewers, or buyers].",
            ),
            q(
                "What was the brief, and how did your idea answer it?",
                "Answered a brief for [goal] with [idea], which [result].",
            ),
            q(
                "What did you deliver with little time or money?",
                "Delivered [what] in [time] on a budget of [amount].",
            ),
            q(
                "Who did you work with, and what was your part?",
                "Worked with [who] as [your part] on [project].",
            ),
            q(
                "Which client came back, or passed on your name?",
                "Hired again by [who] for [project].",
            ),
            q(
                "Which tools or crafts do you know best?",
                "Work in [tool or craft], for example on [project].",
            ),
        ],
    },
    CvQuestionSet {
        kind: CvWorkKind::Management,
        label: "Leading people",
        jobs: "Supervisor, shop manager, head teacher, project manager, owner",
        questions: &[
            q(
                "How many people, and how much money, were you responsible for?",
                "Led [number] people and a budget of [amount].",
            ),
            q(
                "What was not working when you started, and how was it when you left?",
                "Took [what] from [before] to [after] in [time].",
            ),
            q(
                "Who grew in your team, and into what?",
                "Helped [number] people move up to [role].",
            ),
            q(
                "Did fewer people leave, or fall ill, or complain?",
                "Brought [staff turnover or complaints] down from [before] to [after].",
            ),
            q(
                "Which hard decision did you make, and how did you tell people?",
                "Decided to [what] and [how you involved people], with [result].",
            ),
            q(
                "What did you start, open, or close?",
                "Opened [what] in [time], with [result].",
            ),
            q(
                "What did you agree with suppliers, clients, or partners?",
                "Agreed [deal] with [who], worth [amount or benefit].",
            ),
            q(
                "How did you keep things going in a crisis?",
                "Kept [what] running during [crisis] by [what you did].",
            ),
        ],
    },
    CvQuestionSet {
        kind: CvWorkKind::FirstJob,
        label: "First job, or back after a break",
        jobs: "School leaver, graduate, parent returning to work, new to the country",
        questions: &[
            q(
                "Who relies on you, and for what?",
                "Look after [who] by [what you do] [how often].",
            ),
            q(
                "What did you organise: a trip, a match, a party, a move?",
                "Organised [event] for [number] people.",
            ),
            q(
                "Which project at school, college, or home are you proud of?",
                "Made [project] about [topic], and [what came of it].",
            ),
            q(
                "Where did you help without pay?",
                "Helped at [where] for [time], [what you did].",
            ),
            q(
                "Which team, club, or group are you part of, and what is your role?",
                "[Role] in [team or club] since [year].",
            ),
            q(
                "When did someone trust you with money, keys, children, or animals?",
                "Trusted with [what] by [who].",
            ),
            q(
                "What did you teach yourself?",
                "Learned [skill] from [how], and used it to [what].",
            ),
            q(
                "Which languages do you speak, and who do you help with them?",
                "Speak [languages], and translate for [who].",
            ),
            q(
                "What did you keep doing when it was hard?",
                "Kept up [what] for [time] while [what made it hard].",
            ),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_kind_of_work_has_questions_that_end_as_questions() {
        let kinds: HashSet<CvWorkKind> = questions().iter().map(|set| set.kind).collect();
        assert_eq!((questions().len(), kinds.len()), (9, 9));
        for set in questions() {
            assert!((7..=10).contains(&set.questions.len()), "{}", set.label);
            for question in set.questions {
                assert!(
                    question.ask.ends_with('?') && question.ask.len() <= 90,
                    "{}",
                    question.ask
                );
            }
        }
    }

    #[test]
    fn starters_leave_every_fact_open() {
        for question in questions().iter().flat_map(|set| set.questions) {
            let starter = question.starter;
            assert!(starter.contains('[') && starter.ends_with('.'), "{starter}");
            assert_eq!(
                starter.matches('[').count(),
                starter.matches(']').count(),
                "{starter}"
            );
            assert!(!starter.contains(|c: char| c.is_ascii_digit()), "{starter}");
        }
    }

    #[test]
    fn the_browser_gets_the_names_it_expects() {
        let json = serde_json::to_value(questions()).unwrap();
        assert_eq!(json[8]["kind"], "first_job");
        assert!(json[0]["questions"][0]["ask"].is_string());
    }
}
