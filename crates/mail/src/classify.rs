//! What an employer's message says.
//!
//! Subjects are short and may match a single word. Bodies must use the real
//! phrasing of such a message, and are judged one sentence at a time, because
//! the same words mean something else in "if you are selected, we may invite
//! you to an interview" or "unfortunately we cannot reply to everyone".

use jobhelm_core::Signal;

use crate::pattern::Pattern;

/// A sentence about what might happen, or what happens to people in general.
static HYPOTHETICAL: Pattern = Pattern::new(
    r"\bif\ (your | you\ (are | were | have | meet | do | don't | haven't | wish | need | progress) | we | selected | successful | shortlisted
        | there | this | it | invited | chosen | an?\b | the\b)
    | \b(should | were)\ (you | your | we)\ | \b(we | you | they | team | recruiter | employer)\ (may | might)\b
    | \bwhether\ (we | your | to | or\ not)\b | \bonce\ (we | our | your\ application | the\ (team | hiring)) | \bin\ the\ event\b | \bassume\b
    | \b(shortlisted | selected | successful | suitable | qualified)\ (candidates | applicants)\ (will | may | are | would | can | receive | to\b)
    | \b(candidates | applicants)\ (will | are | may | can)\b | \bonly\ (candidates | applicants | those)
    | \b(our | the)\ (interview | hiring | recruitment | selection | application)\ process\ (is | has | includes | consists | involves | usually | typically)
    | \b(usually | typically | normally)\b | \bany\ (job\ )?offers?\b | \b(fraud | scam)",
);
/// "If you are available" is asked of someone who is already invited.
static POLITE: Pattern = Pattern::new(
    r"\bif\ (you\ are | you're | this | that | the\ (time | date) | it)\ (still\ |this\ |is\ |time\ |works\ )*(available | interested | free | happy | works?\b | suits? | convenient | ok | unable)
    | \bif\ you\ (have\ any\ questions | need\ (to\ reschedule | any | a\ different | another))",
);
/// A sentence with one of these says no good news, whatever else is in it.
static NEGATED: Pattern = Pattern::new(
    r"\b(not | unable | cannot | \w+n't | never | no\ longer | without | declined | withdraw\w* | however | unfortunately | sadly | regret\w* | afraid | sorry)\b",
);
static REGRET: Pattern = Pattern::new(r"\b(unfortunately | sadly | regret\w* | afraid | sorry)\b");
/// What is said to everyone who applies: "we cannot reply to every applicant".
static TO_EVERYONE: Pattern = Pattern::new(
    r"\b(every\w* | each | all | individual\w* | only)\b.{0,40}\b(feedback | repl\w+ | respon\w+ | contact\w* | shortlisted | successful)\b
    | \b(feedback | reply | respond | contact | write | answer)\b.{0,40}\b(every\w* | each | all | individual\w* | only | shortlisted | successful)\b",
);
static YOUR_APPLICATION: Pattern = Pattern::new(r"\byour\ (\w+\ )?(application | candidacy)\b");

static OFFER: Pattern = Pattern::new(
    r"\b(pleased | delighted | happy | excited | thrilled | glad | proud | like | love | honou?red | pleasure)\ to\ (formally\ |officially\ |now\ |be\ able\ to\ )*
        (offer\ you\b.{0,80}\b(role | position | post | job | vacancy | place | employment | contract | apprenticeship | internship | placement | traineeship)\b | extend\b.{0,40}\boffer\b | make\ you\b.{0,20}\boffer\b | confirm\b.{0,30}\b(job | employment | your | formal | our)\ offer\b)
    | \b(decided | agreed | chosen)\ to\ offer\ you\b.{0,80}\b(role | position | post | job | vacancy | place | employment | contract | apprenticeship | internship | placement | traineeship)\b
    | \b(job | role | position | post)\ is\ yours\b
    | \bwe\ are\ offering\ you\b.{0,80}\b(role | position | post | job | vacancy | place | employment | contract | apprenticeship | internship | placement | traineeship)\b
    | \b(attached | enclosed | find | sign | review | send\w* | sent)\b.{0,40}\b(offer\ letter | letter\ of\ offer | offer\ of\ employment | contract\ of\ employment | employment\ contract | formal\ offer)\b
    | \b(offer\ letter | letter\ of\ offer | offer\ of\ employment | formal\ offer | contract\ of\ employment | employment\ contract)\b.{0,30}\b(attached | enclosed | below | ready)\b
    | \b(accept | sign | countersign)\ (and\ return\ )?(this | our | your | the)\ (job\ |formal\ )?offer\b
    | \byou\ (have\ been | were | are)\ (selected | chosen | successful)\ (for | as | in\ your\ application\ for)\ (the | our | a | this)\ .{0,50}\b(role | position | post | job | vacancy | place)\b
    | \byou\ (have\ |'ve\ )?got\ the\ (job | role | position | post)\b | \byou've\ been\ (selected | chosen)\ (for | as)\ (the | our)\ .{0,50}\b(role | position | post | job)\b",
);
/// Where a sentence says what someone is offered or chosen for. What follows is
/// the thing itself.
static OFFERED: Pattern = Pattern::new(
    r"\b(offer | offering)\ you\ | \b(selected | chosen | successful)\ (for | as | in\ your\ application\ for)\ ",
);
/// What already happened does not say what comes next: "the role following your
/// interview".
static BEFORE: Pattern = Pattern::new(
    r"\b(following | after | since)\ (your | the | our | a)\ (\w+\ ){0,2}(interviews? | assessment | trial | call | chat | test)(\ (shift | day))?\b",
);
static OFFER_SUBJECT: Pattern = Pattern::new(
    r"\b(job\ offer | offer\ letter | letter\ of\ offer | offer\ of\ (employment | a\ (job | place | position | role)) | employment\ offer | formal\ offer | your\ offer | contract\ of\ employment | employment\ contract)\b
    | ^((re | fwd? | aw):\ *)*offer\ *(: | - | from | for | $)",
);
static OFFER_SUBJECT_TRAP: Pattern = Pattern::new(
    r"\b(special | limited | exclusive | discount | sale | free | expires? | negotiat\w* | tips | how\ to | guide | salary\ data | evaluat\w*)\b | %",
);

static REJECTION: Pattern = Pattern::new(
    r"\b(not | won't | unable\ to | cannot | can't | no\ longer | against)\ (currently\ |able\ to\ |in\ a\ position\ to\ |to\ |be\ |been\ |going\ to\ )*
        (mov(e | ing) | go(ing)? | proceed(ing)? | progress(ing | ed)? | advanc(e | ing | ed) | continu(e | ing) | tak(e | ing | en) | pursu(e | ing | ed) | consider(ed | ing)?)\ 
        (you(r\ application | r\ candidacy | r\ profile | r\ interest)?\ |this\ |it\ |the\ application\ |any\ )*
        (forward | ahead | further | with\ (you | your\ (application | candidacy | profile | interest) | the\ (application | recruitment | hiring | process)) | to\ the\ (next | interview | final) | for\ (this | the)\ (role | position | post | job | vacancy | opening) | on\ this\ occasion | at\ this\ (time | stage | point))
    | \b(mov\w+ | go(ing | ne)? | went | proceed\w* | progress\w*)\ (forward\ |ahead\ )?with\ (an)?(other | different | stronger | alternative | internal | some\ other | the\ other)?\ ?(more\ (experienced | suitable | qualified)\ )?(candidate | applicant | individual)s?\b
    | \b(mov\w+ | go(ing | ne)? | went | proceed\w* | progress\w* | continu\w+)\ (forward\ |ahead\ )?with\ (candidates? | applicants? | someone | people)\ (else | who | whose | that | with)\b
    | \b(in | go(ing | ne)? | mov\w+ | took | taken)\ (in\ )?(a | another)\ different\ direction\b | \b(in | go(ing)?)\ another\ direction\b
    | \b(not | won't | unable\ to | cannot | can't)\ (be\ )?(able\ to\ )?(invit(e | ing) | interview(ing)? | shortlist(ing)? | select(ing)? | hir(e | ing))\ you\ (to | for | an?\b | the\b | on\ this | at\ this)
    | \b(have | has | had)\ (now\ |already\ |since\ |just\ |recently\ )*(filled | appointed\ (someone\ )?(to | for))\ (this | the | our | that)\ (\w+\ ){0,2}(position | role | vacancy | post | job | opening)\b
    | \b(chosen | selected | decided | offered | appointed | pursu\w+ | hired | shortlisted | favou?r\ of)\b.{0,60}\b(another | other | different | stronger | internal | more\ (suitable | qualified | experienced))\ (candidate | applicant | individual)s?\b
    | \b(candidates? | applicants? | others | someone)\ (who | whose)\b.{0,60}\b(more\ closely | closer | better | more\ relevant | stronger)\b
    | \b(application | candidacy | interview | you)\b.{0,50}\b(was | were | has | have | is | are | been)\b.{0,20}\b(unsuccessful | not\ (been\ )?(successful | selected | shortlisted | chosen | accepted) | declined | rejected)\b
    | \bnot\ (be\ )?(been\ )?(successful | selected | shortlisted | chosen)\ (for | on | to | in | at)\b
    | \b((position | role | vacancy | post | job | opening)\ has | (positions | roles | vacancies | posts | jobs | openings)\ have)\ (now\ |already\ |since\ |just\ |recently\ )*(been\ )?(filled | cancelled | canceled | withdrawn)\b
    | \b(position | role | vacancy | post | job | opening)\ is\ no\ longer\ available\b
    | \b(sorry | unfortunately | afraid)[,:]?\ ((but | that | to | say | tell | inform | you)\ )*((we\ have | we've)\ (now\ |already\ |since\ |just\ |recently\ )*closed\ (this | the | our | that)\ (\w+\ ){0,2}(position | role | vacancy | post | job | opening)
        | (this | the | our | that)\ (\w+\ ){0,2}(position | role | vacancy | post | job | opening)\ has\ (now\ |already\ |since\ |just\ |recently\ )*(been\ )?closed)\ ?[.!]?$
    | \bregret\b.{0,60}\byour\ (application | candidacy)\b
    | \b(unable\ to | not\ able\ to | not\ in\ a\ position\ to | not\ going\ to | cannot | can't | won't | not)\ (be\ )?(able\ to\ )?(offer(ing)? | extend(ing)?)\ you\ ((an? | the | this | that | any)\ ([\w-]+\ ){0,2})?(position | role | job | post | place | offer | interview | employment | internship | placement | apprenticeship)\b
    | \b((have | had | need | obliged | forced | sorry | regret | decided)\ to\ (withdraw | rescind) | (have | has | are | am)\ (now\ )?(withdrawn | withdrawing | rescinded | rescinding))\ (the | our | your | this)\ (\w+\ )?offer\b
    | \boffer\ (\w+\ ){0,6}been\ (withdrawn | rescinded)\b | \bnot\ (be\ )?making\ (you\ )?(an?\ |the\ )?offer\b
    | \b(decided | chosen | elected)\ not\ to\ (move | proceed | progress | pursue | continue | take | advance | offer | interview | invite | extend)\b
    | \b(don't | do\ not)\ (think | feel | believe)\b.{0,40}\b(right | good | strong | best)\ (fit | match)\b
    | \b(pursuing | prioriti[sz]ing | focus(ing)?\ on)\ (other\ )?(candidates | applicants)\b
    | \bnot\ (quite\ |exactly\ )?(a\ |the\ )?(right\ |good\ |strong\ |best\ |close\ )*(fit | match)\b",
);
/// A plan changed or new applications are refused, but this one goes on.
static REJECTION_TRAP: Pattern = Pattern::new(
    r"\b((have | we've | had)\ (chosen | selected | picked)\ you | with\ (your | the | our | this)\ (\w+\ )?(interview | call | meeting | chat | visit) | reschedul\w* | postpon\w* | another\ (date | time | day) | (different | alternative)\ (interview\ )?(date | time | day | slot)s? | expenses | sponsor\w* | relocation | technical\ issue
        | (cannot | can't | unable\ to | not\ able\ to)\ (proceed | progress | continue | move | take | go | consider)\b.{0,80}\b(until | unless | without) | application\ (window | period | deadline)
        | no\ longer\ available\ (to | for | on | online))\b",
);
static REJECTION_SUBJECT: Pattern = Pattern::new(
    r"\b(unsuccessful | not\ (been\ )?(selected | successful | shortlisted) | (position | role | vacancy)\ (has\ been\ |is\ )?filled
        | application\ (was\ |has\ been\ )?(declined | rejected))\b",
);

static ASSESSMENT: Pattern = Pattern::new(
    r"\b(complete | take | finish | (selected | chosen | shortlisted)\ for | start | begin | invit\w+ | sit | attend | access | submit | do | attached | attempt | link\ to | sent\ you | assigned | return | record | prepare | send\ you)\b.{0,90}
        \b(assessments? | coding\ (challenge | test | exercise | assessment) | take[-\ ]home | homework\ assignment
        | (skills? | aptitude | online | technical | written | practical | situational\ judge?ment | psychometric | personality | typing | numerical | language | proofreading | writing | translation | drawing | design | knowledge | screening | paid | literacy | numeracy)\ (test | tests | exercise | exam | questionnaire | task)
        | case\ study | work\ sample | hackerrank | codility | codesignal | testgorilla | one-way\ (video\ )?interview | on-demand\ (video\ )?interview | trial\ task | sample\ lesson\ plan)\b
    | \b(assessment | coding\ (challenge | test) | online\ test | take[-\ ]home\ (test | task | assignment | exercise))\b.{0,50}\b(is\ (ready | attached | available | due) | expires | deadline | link | must\ be\ completed | to\ be\ completed | should\ take)\b
    | \b(task | exercise | test | brief)\ (is\ )?(attached | enclosed | below)\b | \b(send | return | email | upload | submit)\b.{0,20}\byour\ (solution | completed\ (task | test | exercise) | answers)\b
    | \bassessment\ (centre | center | day)\b",
);
static ASSESSMENT_TRAP: Pattern = Pattern::new(
    r"\b(thank\w*\b.{0,50}\b(complet\w+ | taking | submit\w+ | attending) | (risk | needs | tax | self | medical | insurance | property)[-\ ]assessment
        | assessment\ (results? | feedback)\b | (received | reviewed | reviewing)\ your\b.{0,30}\b(assessment | test | submission | case))",
);
static ASSESSMENT_SUBJECT: Pattern = Pattern::new(
    r"\b(assessments? | coding\ (challenge | test) | take[-\ ]home | (skills? | writing | aptitude | online | technical | written | typing)\ (test | exercise | task) | case\ study | hackerrank | codility | codesignal)\b",
);
static ASSESSMENT_SUBJECT_TRAP: Pattern = Pattern::new(
    r"\b(risk | needs | tax | self)[-\ ]assessment | \b(tips | guide | how\ to | results? | received | thank\w* | completed | practice)\b",
);

static INTERVIEW: Pattern = Pattern::new(
    r"\b(invit\w+ | schedul\w+ | arrang\w+ | book | booked | set(ting)?\ up | organi[sz]e | confirm\w* | like | love | keen | available | availability | pick | choose | select | offer\w* | attend | join | look\w*\ forward | progress\w* | mov\w+ | advanc\w+ | proceed\w* | selected | shortlisted)\b.{0,110}
        \b(interviews? | phone\ screen | (video | phone | telephone | screening | introductory | intro | zoom | teams | discovery | follow-up | short | quick | brief | \d+[-\ ]minute)\ (call | chat | meeting | conversation)
        | (call | chat | meeting | conversation | time | speak | talk | meet)\ (to\ (discuss | talk | speak | learn | chat | meet | hear) | with\ (you | the | our | me | us) | (the | our)\ (team | hiring | manager | head | principal | director | panel))
        | super\ ?day | (final | next | second | third)\ (round | stage) | trial\ (shift | day) | observed\ lesson | (teaching | lesson)\ demo\w* | demo\ lesson | panel | audition)\b
    | \b(your | the | an?)\ ((phone | video | telephone | virtual | onsite | on-site | in-person | final | second | first | panel | zoom)\ )*interview\ (is | has\ been | will\ be | will\ take | on | at | scheduled | confirmed | confirmation | details | invitation | slot | with)\b
    | \bmade\ it\ (through\ )?to\ the\ (next | second | third | final | interview)\b
    | \b(are\ you | be)\ (free | available)\ (for | on | to)\b.{0,60}\b(call | chat | interview | meeting | talk | meet)\b
    | \binvite\ you\ to\ (meet | visit | come | speak | talk | chat)\b
    | \bfor\ (your | the | an)\ ((phone | video | final | second | first | panel)\ )?interview\b
    | \b(like | love | keen | delighted | happy | want)\ to\ (meet | interview | see)\ you\b | \bcan\ you\ (meet | talk | speak | come\ in)\b
    | \b(call\ you | speak\ (with | to)\ you | meet\ you | talk\ (with | to)\ you)\b.{0,60}\b(role | position | application | experience | background | vacancy | job | opportunity | monday | tuesday | wednesday | thursday | friday)\b",
);
static INTERVIEW_TRAP: Pattern = Pattern::new(
    r"\b(interview\ (tips? | questions | guides? | prep\w* | advice | skills | coach\w* | techniques? | workshop | experience\ survey | series | podcast | with\ the\ (author | director | founder)) | mock\ interview
        | ace\ (your | the)\ | how\ to\ (interview | prepare | ace)
        | (thank\w* | enjoyed | appreciate\w* | pleasure | grateful)\b.{0,90}\b(interview\w* | meeting | speaking | talking | time | conversation | coming))\b",
);
static INTERVIEW_SUBJECT: Pattern = Pattern::new(
    r"\b(interview\w* | phone\ screen | screening\ call | intro(ductory)?\ call | super\ ?day | (final | next | second)\ round | trial\ (shift | day) | call\ with\ (the | our))\b",
);
static INTERVIEW_SUBJECT_TRAP: Pattern = Pattern::new(
    r"\binterview\ (tips? | questions | guides? | prep\w* | advice | skills | coach\w* | techniques? | workshop | expenses? | survey | feedback | experience | series | podcast | process)
    | \b(mock | how\ to | ace | thank\w* | survey | feedback | after\ your | following\ your)\b",
);

static RECEIVED: Pattern = Pattern::new(
    r"\b(received | receipt\ of | got)\ (your | the)\ ((completed | recent | job | online)\ )*(application | cv | resume | r\u{e9}sum\u{e9} | submission | materials | documents)\b
    | \bthank(s | \ you)\b.{0,40}\b(applying | (your | the)\ (recent\ )?(job\ )?application | submitting\ your | (your\ )?interest\ in | sending\ (us\ )?your)\b
    | \bapplication\b.{0,60}\b(has\ been | was | is)\ (successfully\ )?(received | submitted | sent | complete\b | under\ review | being\ reviewed | in\ review)
    | \bsuccessfully\ (submitted | applied | received | completed\ your\ application)\b | \byou\ (have\ |'ve\ )?(successfully\ )?applied\ (for | to)\b
    | \b(review | reviewing | consider | considering)\ your\ (application | cv | resume | profile | qualifications)\b",
);
static RECEIVED_SUBJECT: Pattern = Pattern::new(
    r"\bapplication\ (received | submitted | confirmation | complete | acknowledg\w*)\b | \bthank(s | \ you)\ for\ (applying | your\ (application | interest | submission))
    | \b(received | got)\ your\ (application | cv | resume | submission)\b | \byour\ application\b.{0,60}\b(was\ sent | (has\ been | was)\ (received | submitted))
    | \b(confirmation | receipt | acknowledg\w*)\ of\ (your\ )?(job\ )?application\b",
);

#[cfg(test)]
static ALL: [&Pattern; 24] = [
    &HYPOTHETICAL,
    &POLITE,
    &NEGATED,
    &REGRET,
    &TO_EVERYONE,
    &YOUR_APPLICATION,
    &OFFER,
    &OFFERED,
    &BEFORE,
    &OFFER_SUBJECT,
    &OFFER_SUBJECT_TRAP,
    &REJECTION,
    &REJECTION_TRAP,
    &REJECTION_SUBJECT,
    &ASSESSMENT,
    &ASSESSMENT_TRAP,
    &ASSESSMENT_SUBJECT,
    &ASSESSMENT_SUBJECT_TRAP,
    &INTERVIEW,
    &INTERVIEW_TRAP,
    &INTERVIEW_SUBJECT,
    &INTERVIEW_SUBJECT_TRAP,
    &RECEIVED,
    &RECEIVED_SUBJECT,
];

/// Judges what a job message says, from its subject and the start of its text.
///
/// The most important reading wins: an offer, a test, an interview, and a
/// receipt. A sentence with a "not" or an "unfortunately" in it is never good
/// news. A no next to good news, and regret without a plain no, are left to the
/// user. A place in a talent pool is no offer, so a no that it softens stays one.
/// English phrasing is understood; anything else is [`Signal::Other`], which
/// changes nothing until the user decides.
#[must_use]
pub fn classify(subject: &str, body: &str) -> Signal {
    let subject = tidy(subject);
    let sentences = sentences(body);
    let any = |test: &dyn Fn(&str) -> bool| sentences.iter().any(|sentence| test(sentence));
    let titled = || {
        let says = |pattern: &Pattern, trap: &Pattern| {
            pattern.is_match(&subject) && !trap.is_match(&subject) && !NEGATED.is_match(&subject)
        };
        if says(&OFFER_SUBJECT, &OFFER_SUBJECT_TRAP) {
            Some(Signal::Offer)
        } else if says(&ASSESSMENT_SUBJECT, &ASSESSMENT_SUBJECT_TRAP) {
            Some(Signal::Assessment)
        } else if says(&INTERVIEW_SUBJECT, &INTERVIEW_SUBJECT_TRAP) {
            Some(Signal::Interview)
        } else {
            None
        }
    };

    if any(&is_rejection) || REJECTION_SUBJECT.is_match(&subject) {
        return if any(&has_good_news) || titled().is_some() {
            Signal::Other
        } else {
            Signal::Rejection
        };
    }
    if any(&is_regret) || is_regret(&subject) {
        return Signal::Other;
    }
    let in_body = [is_offer, is_assessment, is_interview]
        .iter()
        .zip([Signal::Offer, Signal::Assessment, Signal::Interview])
        .find(|(says, _)| any(&|sentence| says(sentence) && !NEGATED.is_match(sentence)))
        .map(|(_, signal)| signal);
    let about_an_offer = titled().filter(|signal| *signal == Signal::Offer);
    if let Some(signal) = about_an_offer.or(in_body) {
        return signal;
    }
    if any(&is_doubtful) {
        return Signal::Other;
    }
    if let Some(signal) = titled() {
        return signal;
    }
    if any(&|sentence| RECEIVED.is_match(sentence)) || RECEIVED_SUBJECT.is_match(&subject) {
        Signal::Received
    } else {
        Signal::Other
    }
}

/// True when a part of a sentence is good news, although another part may not be:
/// "the Chef role has been filled, but we would like to invite you".
fn has_good_news(sentence: &str) -> bool {
    let divided = [" but ", " and ", " so ", ": "]
        .iter()
        .fold(sentence.to_owned(), |text, word| text.replace(word, ","));
    let is_news = |text: &str| is_offer(text) || is_assessment(text) || is_interview(text);
    is_news(sentence)
        && divided
            .split(',')
            .any(|part| is_news(part.trim()) && !NEGATED.is_match(part))
}

fn is_regret(sentence: &str) -> bool {
    let is_general = TO_EVERYONE.is_match(sentence) && !YOUR_APPLICATION.is_match(sentence);
    REGRET.is_match(sentence) && !is_general
}

/// True when a sentence takes back a next step, or says what is not done with the application.
fn is_doubtful(sentence: &str) -> bool {
    NEGATED.is_match(sentence)
        && !is_hypothetical(sentence)
        && (is_offer(sentence)
            || is_assessment(sentence)
            || is_interview(sentence)
            || YOUR_APPLICATION.is_match(sentence))
}

fn is_hypothetical(sentence: &str) -> bool {
    HYPOTHETICAL.is_match(sentence) && !POLITE.is_match(sentence)
}

fn is_offer(sentence: &str) -> bool {
    OFFER.is_match(sentence)
        && !is_one_step_further(sentence)
        && (offers_a_job(sentence) || !OFFERED.is_match(sentence))
        && !is_hypothetical(sentence)
}

/// Names for a job.
const JOBS: &[&str] = &[
    "role",
    "position",
    "post",
    "job",
    "vacancy",
    "employment",
    "contract",
    "apprenticeship",
    "internship",
    "placement",
    "traineeship",
];
/// What makes the job in front of it only a description.
const OF_A_JOB: &[&str] = &[
    "interview",
    "interviews",
    "application",
    "trial",
    "assessment",
    "test",
    "fair",
    "coaching",
    "description",
    "alert",
    "alerts",
    "search",
    "shadowing",
    "opportunity",
    "opportunities",
    "centre",
    "center",
    "call",
    "chat",
    "discussion",
    "play",
    "ad",
    "advert",
];
/// What a place is on when it is a job or a way into one.
const SCHEMES: &[&str] = &[
    "programme",
    "program",
    "scheme",
    "apprenticeship",
    "internship",
    "placement",
    "traineeship",
];
/// What else can be offered, and words that lead away from what is offered.
const OTHERS: &[&str] = &[
    "interview",
    "interviews",
    "call",
    "chat",
    "slot",
    "slots",
    "time",
    "times",
    "date",
    "dates",
    "discount",
    "free",
    "trial",
    "assessment",
    "feedback",
    "voucher",
    "coupon",
    "coaching",
    "opportunity",
    "chance",
    "test",
    "exercise",
    "task",
    "webinar",
    "workshop",
    "tour",
    "visit",
    "help",
    "advice",
    "off",
    "about",
    "for",
    "to",
    "at",
    "with",
    "and",
    "on",
    "in",
    "of",
    "regarding",
    "stage",
    "round",
    "step",
    "shortlist",
];

/// True when someone is told that they were chosen, and then what comes next.
/// They got one step further, which is not an offer yet.
fn is_one_step_further(sentence: &str) -> bool {
    let told = BEFORE
        .find(sentence)
        .map_or(sentence, |at| sentence.get(..at).unwrap_or_default());
    !told.to_lowercase().contains("offer")
        && (INTERVIEW.is_match(told) || ASSESSMENT.is_match(told))
}

/// True when the first thing that is offered is a job. Its title can hold any
/// word, as in "the post of Call Handler", so only what comes before the noun
/// and right after it can say otherwise: "a job interview" is no job.
fn offers_a_job(sentence: &str) -> bool {
    let Some(start) = OFFERED.find_end(sentence) else {
        return false;
    };
    let rest = BEFORE
        .find(&sentence[start..])
        .map_or(&sentence[start..], |at| &sentence[start..start + at]);
    let plain = |word: &str| {
        word.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let mut words = rest.split_whitespace().take(10).peekable();
    while let Some(word) = words.next() {
        let is_title = word.starts_with(char::is_uppercase);
        let name = plain(word);
        if JOBS.contains(&name.as_str()) {
            let ends = word.ends_with([',', '.', '!', ';', ':', ')']);
            return ends
                || !words
                    .peek()
                    .is_some_and(|next| OF_A_JOB.contains(&plain(next).as_str()));
        }
        if name == "place" {
            return words.any(|word| SCHEMES.contains(&plain(word).as_str()));
        }
        if !is_title && OTHERS.contains(&name.as_str()) {
            return false;
        }
    }
    false
}

fn is_rejection(sentence: &str) -> bool {
    REJECTION.is_match(sentence) && !REJECTION_TRAP.is_match(sentence) && !is_hypothetical(sentence)
}

fn is_assessment(sentence: &str) -> bool {
    ASSESSMENT.is_match(sentence)
        && !ASSESSMENT_TRAP.is_match(sentence)
        && !is_hypothetical(sentence)
}

fn is_interview(sentence: &str) -> bool {
    INTERVIEW.is_match(sentence) && !INTERVIEW_TRAP.is_match(sentence) && !is_hypothetical(sentence)
}

/// Typographic quotes and dashes as plain ones, and single spaces.
fn tidy(text: &str) -> String {
    let plain: String = text
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{2bc}' => '\'',
            '\u{2010}'..='\u{2015}' => '-',
            c => c,
        })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Splits at sentence ends and blank lines. A single line break is only
/// wrapping, which plain-text mail does in the middle of sentences.
fn sentences(body: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    for paragraph in body.replace("\r\n", "\n").split("\n\n") {
        let paragraph = tidy(paragraph);
        let mut start = 0;
        for (at, mark) in paragraph.match_indices(['.', '!', '?', ';']) {
            let end = at + mark.len();
            if paragraph[end..].starts_with(' ') {
                sentences.push(paragraph[start..end].trim().to_owned());
                start = end;
            }
        }
        sentences.push(paragraph[start..].trim().to_owned());
    }
    sentences.retain(|sentence| !sentence.is_empty());
    sentences
}

#[cfg(test)]
mod tests;
