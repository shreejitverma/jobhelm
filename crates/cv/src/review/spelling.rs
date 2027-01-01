//! Spelling and small grammar slips. A false alarm is worse than a miss, so a word is only
//! questioned when it is one slip away from an everyday word and nothing explains it.

use super::document::{Document, Item, Section, small_words};
use super::patterns::{ARTICLE, EMAIL, LOWER_I, PHONE_LABEL, PHRASES};
use crate::dictionary::{is_known, near};
use crate::terms;
use crate::words::{Token, fold, tokens};
use std::collections::{HashMap, HashSet};

/// Misspellings that are never right, and what was meant.
const CERTAIN: &[(&str, &str)] = &[
    ("accomodate", "accommodate"),
    ("accomodated", "accommodated"),
    ("accomodation", "accommodation"),
    ("accross", "across"),
    ("acheive", "achieve"),
    ("acheived", "achieved"),
    ("acheivement", "achievement"),
    ("acheivements", "achievements"),
    ("acheiving", "achieving"),
    ("acommodate", "accommodate"),
    ("acomplished", "accomplished"),
    ("acquaintence", "acquaintance"),
    ("adminstration", "administration"),
    ("adminstrative", "administrative"),
    ("adress", "address"),
    ("adressed", "addressed"),
    ("agressive", "aggressive"),
    ("alot", "a lot"),
    ("ammount", "amount"),
    ("analysys", "analysis"),
    ("apparant", "apparent"),
    ("appartment", "apartment"),
    ("apprentiship", "apprenticeship"),
    ("aquire", "acquire"),
    ("aquired", "acquired"),
    ("arguement", "argument"),
    ("assesment", "assessment"),
    ("assesments", "assessments"),
    ("assisstant", "assistant"),
    ("assistence", "assistance"),
    ("assitant", "assistant"),
    ("atleast", "at least"),
    ("attendence", "attendance"),
    ("availible", "available"),
    ("aviable", "available"),
    ("basicly", "basically"),
    ("beautifull", "beautiful"),
    ("becuase", "because"),
    ("begining", "beginning"),
    ("beleive", "believe"),
    ("benifit", "benefit"),
    ("benifits", "benefits"),
    ("buisness", "business"),
    ("bussiness", "business"),
    ("busineses", "businesses"),
    ("carreer", "career"),
    ("catagory", "category"),
    ("certificat", "certificate"),
    ("challange", "challenge"),
    ("challanges", "challenges"),
    ("challanging", "challenging"),
    ("collaegue", "colleague"),
    ("collaegues", "colleagues"),
    ("colleage", "colleague"),
    ("colleages", "colleagues"),
    ("collegue", "colleague"),
    ("collegues", "colleagues"),
    ("comittee", "committee"),
    ("commited", "committed"),
    ("commitee", "committee"),
    ("committment", "commitment"),
    ("communciation", "communication"),
    ("comunicate", "communicate"),
    ("comunication", "communication"),
    ("compatable", "compatible"),
    ("completly", "completely"),
    ("concious", "conscious"),
    ("consistant", "consistent"),
    ("consistantly", "consistently"),
    ("convienient", "convenient"),
    ("coordinater", "coordinator"),
    ("critisism", "criticism"),
    ("curiculum", "curriculum"),
    ("curriculam", "curriculum"),
    ("custmer", "customer"),
    ("custmers", "customers"),
    ("definately", "definitely"),
    ("definitly", "definitely"),
    ("develope", "develop"),
    ("developement", "development"),
    ("devloped", "developed"),
    ("diffrent", "different"),
    ("dilligent", "diligent"),
    ("disapoint", "disappoint"),
    ("effecient", "efficient"),
    ("effeciently", "efficiently"),
    ("efficency", "efficiency"),
    ("embarass", "embarrass"),
    ("enviroment", "environment"),
    ("enviromental", "environmental"),
    ("enviroments", "environments"),
    ("equiptment", "equipment"),
    ("excelent", "excellent"),
    ("excellant", "excellent"),
    ("existance", "existence"),
    ("expereince", "experience"),
    ("expereinced", "experienced"),
    ("experiance", "experience"),
    ("experianced", "experienced"),
    ("experince", "experience"),
    ("experienece", "experience"),
    ("explaination", "explanation"),
    ("familar", "familiar"),
    ("finaly", "finally"),
    ("flexability", "flexibility"),
    ("forcast", "forecast"),
    ("fourty", "forty"),
    ("freind", "friend"),
    ("freindly", "friendly"),
    ("futher", "further"),
    ("garantee", "guarantee"),
    ("goverment", "government"),
    ("guidence", "guidance"),
    ("happend", "happened"),
    ("heirarchy", "hierarchy"),
    ("hygeine", "hygiene"),
    ("hygene", "hygiene"),
    ("immediatly", "immediately"),
    ("implimented", "implemented"),
    ("independant", "independent"),
    ("independantly", "independently"),
    ("infact", "in fact"),
    ("initative", "initiative"),
    ("intrest", "interest"),
    ("intrested", "interested"),
    ("intresting", "interesting"),
    ("knowlege", "knowledge"),
    ("liase", "liaise"),
    ("liased", "liaised"),
    ("liasing", "liaising"),
    ("liason", "liaison"),
    ("libary", "library"),
    ("lisence", "licence or license"),
    ("maintainance", "maintenance"),
    ("maintanance", "maintenance"),
    ("maintenence", "maintenance"),
    ("maintence", "maintenance"),
    ("managable", "manageable"),
    ("managament", "management"),
    ("managment", "management"),
    ("mangement", "management"),
    ("millenium", "millennium"),
    ("neccessary", "necessary"),
    ("necesary", "necessary"),
    ("negociate", "negotiate"),
    ("negociated", "negotiated"),
    ("noticable", "noticeable"),
    ("occured", "occurred"),
    ("occurence", "occurrence"),
    ("oportunity", "opportunity"),
    ("opperate", "operate"),
    ("opperated", "operated"),
    ("oppertunity", "opportunity"),
    ("oppurtunity", "opportunity"),
    ("organisaton", "organisation"),
    ("organizaton", "organization"),
    ("paitent", "patient"),
    ("paitents", "patients"),
    ("parrallel", "parallel"),
    ("particpated", "participated"),
    ("passtime", "pastime"),
    ("perfomance", "performance"),
    ("performence", "performance"),
    ("permanant", "permanent"),
    ("persistant", "persistent"),
    ("personel", "personnel"),
    ("posession", "possession"),
    ("possition", "position"),
    ("practicle", "practical"),
    ("preperation", "preparation"),
    ("prefered", "preferred"),
    ("priviledge", "privilege"),
    ("probaly", "probably"),
    ("proccess", "process"),
    ("profesional", "professional"),
    ("professionaly", "professionally"),
    ("proffesional", "professional"),
    ("proffessional", "professional"),
    ("pronounciation", "pronunciation"),
    ("qualifed", "qualified"),
    ("qualitys", "qualities"),
    ("recieve", "receive"),
    ("recieved", "received"),
    ("recieving", "receiving"),
    ("reccomend", "recommend"),
    ("reccomended", "recommended"),
    ("recomend", "recommend"),
    ("recomended", "recommended"),
    ("refered", "referred"),
    ("referance", "reference"),
    ("referances", "references"),
    ("relevent", "relevant"),
    ("reliablity", "reliability"),
    ("repetative", "repetitive"),
    ("resourse", "resource"),
    ("resourses", "resources"),
    ("responsability", "responsibility"),
    ("responsabilities", "responsibilities"),
    ("responsable", "responsible"),
    ("responsibilites", "responsibilities"),
    ("responsiblity", "responsibility"),
    ("responsibilty", "responsibility"),
    ("restaraunt", "restaurant"),
    ("restraunt", "restaurant"),
    ("resturant", "restaurant"),
    ("saftey", "safety"),
    ("scedule", "schedule"),
    ("schedual", "schedule"),
    ("secratary", "secretary"),
    ("seperate", "separate"),
    ("seperated", "separated"),
    ("seperately", "separately"),
    ("sincerly", "sincerely"),
    ("skillfull", "skilful or skillful"),
    ("specialy", "specially"),
    ("strenght", "strength"),
    ("strenghts", "strengths"),
    ("succeded", "succeeded"),
    ("succesful", "successful"),
    ("succesfully", "successfully"),
    ("successfull", "successful"),
    ("successfuly", "successfully"),
    ("sucessful", "successful"),
    ("sucessfully", "successfully"),
    ("supervisoin", "supervision"),
    ("suppport", "support"),
    ("technicain", "technician"),
    ("technicial", "technical"),
    ("tommorow", "tomorrow"),
    ("tomorow", "tomorrow"),
    ("truely", "truly"),
    ("unfortunatly", "unfortunately"),
    ("untill", "until"),
    ("usefull", "useful"),
    ("usualy", "usually"),
    ("vehical", "vehicle"),
    ("vehicals", "vehicles"),
    ("vetinary", "veterinary"),
    ("volenteer", "volunteer"),
    ("volounteer", "volunteer"),
    ("voluntered", "volunteered"),
    ("volunter", "volunteer"),
    ("warehose", "warehouse"),
    ("writting", "writing"),
];

/// Common misspellings that are also surnames or, as a calender, a machine, so they are only
/// asked about. Every entry of
/// [`CERTAIN`] was compared with the surnames of the US census of 2010 (those of 100 people or
/// more) and with given names from the US census of 1990 and from France, 1900 to 2021.
const ALSO_NAMES: &[(&str, &str)] = &[
    ("calender", "calendar"),
    ("calenders", "calendars"),
    ("grammer", "grammar"),
    ("speach", "speech"),
    ("suprise", "surprise"),
    ("teh", "the"),
    ("thier", "their"),
    ("wich", "which"),
];

/// Entries of [`CERTAIN`] that are right in French: "Certificat d'aptitude professionnelle".
const ALSO_FRENCH: &[&str] = &["certificat", "independant", "responsable"];

/// What stands next to a calender, the machine that presses paper, rubber, and cloth.
const NEAR_A_CALENDER: &[&str] = &[
    "assistant",
    "cloth",
    "fabric",
    "film",
    "foil",
    "hand",
    "helper",
    "line",
    "lines",
    "machine",
    "machines",
    "operation",
    "operator",
    "operators",
    "paper",
    "plastic",
    "press",
    "roll",
    "roller",
    "rollers",
    "rolls",
    "room",
    "rubber",
    "stack",
    "supervisor",
    "technician",
    "tender",
    "textile",
];

/// Lines at the top that hold the person's name, address, and links.
const NAME_LINES: usize = 5;

/// Words longer than this are no slips, and looking them up takes long.
const LONGEST_QUESTIONED: usize = 30;

/// Most unknown words looked up in one CV. A text with more is not English prose.
const MAX_QUESTIONED: usize = 500;

/// A word or phrase with a slip in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Slip {
    pub line: usize,
    /// As the CV has it.
    pub written: String,
    pub meant: String,
}

/// What was found, from sure to unsure.
#[derive(Debug, Default)]
pub(super) struct Slips {
    /// Words that are certainly misspelled.
    pub certain: Vec<Slip>,
    /// Words that look misspelled, and could be a name or a term.
    pub unsure: Vec<Slip>,
    /// Small grammar slips.
    pub grammar: Vec<Slip>,
}

/// `accepted` are words the person has said are right. Their word is final.
pub(super) fn find(document: &Document<'_>, accepted: &[String]) -> Slips {
    let accepted: HashSet<String> = accepted.iter().map(|word| fold(word.trim())).collect();
    let mut slips = Slips::default();
    let mut left = MAX_QUESTIONED;
    for item in &document.items {
        let tokens = tokens(&item.text);
        if is_foreign(&item.text, &tokens) {
            continue;
        }
        let near_contact = !item.bullet && is_near_contact(document, item.line);
        words(
            item,
            &tokens,
            near_contact,
            &accepted,
            &mut left,
            &mut slips,
        );
        grammar(item, &mut slips);
    }
    // A word used again and again is a term of the trade, and not a slip.
    let unsure = std::mem::take(&mut slips.unsure);
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for slip in &unsure {
        *uses.entry(&slip.written).or_default() += 1;
    }
    slips.unsure = unsure
        .iter()
        .filter(|slip| uses[slip.written.as_str()] < 3)
        .cloned()
        .collect();
    for list in [&mut slips.certain, &mut slips.unsure, &mut slips.grammar] {
        let mut seen = HashSet::new();
        list.retain(|slip| seen.insert(slip.written.to_lowercase()));
    }
    slips
}

/// True when a line is in another language, as in a quotation or a foreign title.
fn is_foreign(text: &str, tokens: &[Token]) -> bool {
    let (english, other) = small_words(text);
    if english > other {
        // Someone who makes many slips needs the help the most.
        return false;
    }
    if other >= 2 && other > english {
        return true;
    }
    let long: Vec<&str> = tokens
        .iter()
        .map(|token| &text[token.start..token.end])
        .filter(|word| word.len() >= 4 && word.chars().all(char::is_lowercase))
        .collect();
    let unknown = long.iter().filter(|word| !is_known(word)).count();
    unknown >= 2 && unknown * 4 >= long.len()
}

fn words(
    item: &Item,
    tokens: &[Token],
    near_contact: bool,
    accepted: &HashSet<String>,
    left: &mut usize,
    slips: &mut Slips,
) {
    let text = item.text.as_str();
    let (english, other) = small_words(text);
    for (index, token) in tokens.iter().enumerate() {
        let word = &text[token.start..token.end];
        let slip = |meant: &str| Slip {
            line: item.line,
            written: word.to_owned(),
            meant: meant.to_owned(),
        };
        let folded = fold(word);
        if is_part_of_a_name(text, token)
            || accepted.contains(&folded)
            || (near_contact && word.starts_with(char::is_uppercase))
        {
            continue;
        }
        if let Some((_, meant)) = CERTAIN.iter().find(|(wrong, _)| *wrong == folded) {
            if !ALSO_FRENCH.contains(&folded.as_str()) || (word.is_ascii() && english > other) {
                slips.certain.push(slip(meant));
            } else if word.bytes().all(|byte| byte.is_ascii_lowercase()) {
                slips.unsure.push(slip(meant));
            }
        } else if let Some((_, meant)) = ALSO_NAMES.iter().find(|(wrong, _)| *wrong == folded) {
            // With a capital it is a name, unless the capital only opens the line.
            let beside = |at: Option<usize>| {
                at.and_then(|at| tokens.get(at)).is_some_and(|token| {
                    NEAR_A_CALENDER.contains(&fold(&text[token.start..token.end]).as_str())
                })
            };
            let is_machine = folded.starts_with("calender")
                && (beside(index.checked_sub(1)) || beside(Some(index + 1)));
            if !is_machine
                && (word.starts_with(char::is_lowercase) || opens_a_sentence(text, tokens, index))
            {
                slips.unsure.push(slip(meant));
            }
        } else if *left > 0
            && may_be_questioned(item, tokens, index)
            && !is_known(&folded)
            && terms::find(word).is_empty()
        {
            *left -= 1;
            if let Some(meant) = near(&folded) {
                slips.unsure.push(slip(&meant));
            }
        }
    }
}

/// True at the top of the CV, and next to an email address or a phone number.
fn is_near_contact(document: &Document<'_>, line: usize) -> bool {
    let holds_contact = |line: usize| {
        document
            .lines
            .get(line)
            .is_some_and(|line| EMAIL.is_match(line.text) || PHONE_LABEL.is_match(line.text))
    };
    (line < NAME_LINES && document.section_of(line) == Section::Top)
        || document.section_of(line) == Section::Contact
        || (line.saturating_sub(1)..=line + 1).any(holds_contact)
}

/// True for the first word of a line that goes on in small letters.
fn opens_a_sentence(text: &str, tokens: &[Token], index: usize) -> bool {
    index == 0
        && tokens
            .get(1)
            .is_some_and(|next| text[next.start..].starts_with(char::is_lowercase))
}

/// True inside a link, an address, or a file name. Digits, `&`, and inner dots are part of a
/// word, so such words match nothing below.
fn is_part_of_a_name(text: &str, token: &Token) -> bool {
    let before = text[..token.start].chars().next_back();
    let next = text[token.end..].chars().next();
    before.is_some_and(|c| matches!(c, '@' | '.' | '_' | '/' | '\\' | '#' | '+'))
        || next.is_some_and(|c| matches!(c, '@' | '_' | '/' | '\\'))
}

/// Only plain words in running text. Names and places have capitals, and lists of skills are
/// full of products.
fn may_be_questioned(item: &Item, tokens: &[Token], index: usize) -> bool {
    let text = item.text.as_str();
    let token = &tokens[index];
    let word = &text[token.start..token.end];
    let plain = (6..=LONGEST_QUESTIONED).contains(&word.len())
        && word.bytes().all(|byte| byte.is_ascii_alphabetic());
    let running = !matches!(
        item.section,
        Section::Top
            | Section::Contact
            | Section::Skills
            | Section::Languages
            | Section::Publications
    ) && tokens.len() >= 3;
    let hyphen = |c: Option<char>| matches!(c, Some('-' | '\u{2010}' | '\u{2011}'));
    let compound =
        hyphen(text[..token.start].chars().next_back()) || hyphen(text[token.end..].chars().next());
    if !plain || !running || compound {
        return false;
    }
    if word.bytes().all(|byte| byte.is_ascii_lowercase()) {
        return true;
    }
    // The first word of a point is most often a verb, and can also be a name.
    let verb = (word.ends_with("ed") || word.ends_with("ing")) && word.len() >= 7;
    let only_first_capital = word.bytes().skip(1).all(|byte| byte.is_ascii_lowercase());
    item.bullet && opens_a_sentence(text, tokens, index) && verb && only_first_capital
}

fn grammar(item: &Item, slips: &mut Slips) {
    let text = item.text.as_str();
    let mut add = |written: &str, meant: String| {
        slips.grammar.push(Slip {
            line: item.line,
            written: written.to_owned(),
            meant,
        });
    };
    for (pattern, right) in PHRASES.iter() {
        for found in pattern.captures_iter(text) {
            let whole = found.get(0).map_or("", |whole| whole.as_str());
            let of_course = text[found.get(0).map_or(0, |whole| whole.end())..]
                .trim_start()
                .starts_with("course");
            if !of_course {
                let mut meant = String::new();
                found.expand(right, &mut meant);
                add(whole, meant);
            }
        }
    }
    if let Some(found) = LOWER_I.captures(text)
        && let Some(written) = found.get(1)
    {
        add(written.as_str(), written.as_str().replacen('i', "I", 1));
    }
    for found in ARTICLE.captures_iter(text) {
        let (article, word) = (&found[1], &found[2]);
        // "Grade A and B", "vitamin a or b".
        if ["and", "are", "for", "the", "was"].contains(&word) {
            continue;
        }
        let meant = match article_for(word) {
            Some(right) if !right.eq_ignore_ascii_case(article) && is_known(word) => right,
            _ => continue,
        };
        add(&format!("{article} {word}"), format!("{meant} {word}"));
    }
}

/// "a" or "an", where the spelling makes the sound certain.
fn article_for(word: &str) -> Option<&'static str> {
    const SOUNDS_LIKE_YOU_OR_ONE: &[&str] = &[
        "eu", "ew", "uni", "unan", "use", "usu", "usa", "ute", "uti", "uto", "ura", "ure", "uri",
        "uro", "ub", "uk", "one", "once",
    ];
    const SOUNDS_LIKE_UN: &[&str] = &[
        "unima", "unimpa", "unimpe", "unimpo", "unimpr", "unin", "unide", "unidio", "unign",
        "unill", "oner",
    ];
    let starts = |list: &[&str]| list.iter().any(|start| word.starts_with(start));
    match word.chars().next()? {
        // "An hour" and "a house", and in Britain "an hotel".
        'h' | 'y' => None,
        'a' | 'e' | 'i' | 'o' | 'u' => {
            (!starts(SOUNDS_LIKE_YOU_OR_ONE) || starts(SOUNDS_LIKE_UN)).then_some("an")
        }
        _ => Some("a"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::from_text;
    use crate::words::fold;

    fn slips(points: &str) -> Slips {
        let cv = from_text(&format!("Ana Ruiz\n\nExperience\n{points}")).unwrap();
        find(&Document::new(&cv, 2026), &[])
    }

    fn pairs(slips: &[Slip]) -> Vec<(&str, &str)> {
        slips
            .iter()
            .map(|slip| (slip.written.as_str(), slip.meant.as_str()))
            .collect()
    }

    #[test]
    fn sure_and_unsure_words_are_kept_apart() {
        let slips = slips(
            "- Recieved an award and worked with custoemrs\n- Orgainzed the rota\n- Responsable for stock",
        );
        assert_eq!(
            pairs(&slips.certain),
            [("Recieved", "received"), ("Responsable", "responsible")]
        );
        assert_eq!(
            pairs(&slips.unsure),
            [("custoemrs", "customers"), ("Orgainzed", "organized")]
        );
    }

    #[test]
    fn names_terms_and_both_spellings_are_left_alone() {
        for line in [
            "- Organised colour-coded programmes at the centre and labelled every catalogue",
            "- Organized color-coded programs at the center and labeled every catalog",
            "- Worked with Jhon Smyth, Micheal Browne and Siobhan at Lidl, Huddersfeld and Loughborogh",
            "- Cleared nftables rules, ran kubectl and pytest, and wrote to ana.ruiz@exampel.com",
            "- Ran the mise en place as commis and chef de partie",
            "- Kept the backend and frontend schemas in step on github.com/exampel/managr",
            "- Led pre-op checks, cannulation, venepuncture and catheterisation",
            "- Hablaba con los clientes y preparaba los pedidos",
            "- Responsable de la couche technique et des groupes de travail",
            "- Fareed helped me, and Mohammed trained us",
        ] {
            let slips = slips(line);
            assert_eq!(pairs(&slips.certain), [], "{line}");
            assert_eq!(pairs(&slips.unsure), [], "{line}");
            assert_eq!(pairs(&slips.grammar), [], "{line}");
        }
    }

    #[test]
    fn french_words_are_not_called_wrong() {
        for line in [
            "- Certificat d'aptitude professionnelle, Cuisine",
            "- Ind\u{e9}pendant, Lyon",
            "- Worked as an ind\u{e9}pendant for two years in the city",
            "- Responsable Cuisine, Hotel du Lac",
        ] {
            assert_eq!(pairs(&slips(line).certain), [], "{line}");
        }
        let slips = slips("- Gave independant advice to the team");
        assert_eq!(pairs(&slips.certain), [("independant", "independent")]);
    }

    #[test]
    fn a_word_without_end_is_not_looked_up() {
        let start = std::time::Instant::now();
        let long = "custoemr".repeat(20_000);
        assert_eq!(
            questioned(&format!("- Served each {long} and the team")),
            [""; 0]
        );
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn a_calender_is_a_machine_next_to_its_trade() {
        for line in [
            "Calender operator, Acme Paper",
            "Calender operator",
            "- Calender operator on the night shift",
            "- Worked as a calender operator for three years",
            "- Cleaned the rubber calender and changed the calender rolls",
            "- Trained under Ana Calender in Leeds",
        ] {
            let slips = slips(line);
            assert_eq!(pairs(&slips.certain), [], "{line}");
            assert_eq!(pairs(&slips.unsure), [], "{line}");
        }
        // Anywhere else it is asked about, and never called wrong.
        let slips = slips("- Kept the calender of the director");
        assert_eq!(pairs(&slips.certain), []);
        assert_eq!(pairs(&slips.unsure), [("calender", "calendar")]);
    }

    #[test]
    fn a_word_used_three_times_is_a_term() {
        let line = "- Cleaned the grindle before each shift\n";
        assert_eq!(
            slips(line).unsure.len(),
            usize::from(near("grindle").is_some())
        );
        assert_eq!(slips(&line.repeat(3)).unsure.len(), 0);
    }

    #[test]
    fn grammar_slips_are_found() {
        for (line, written, meant) in [
            (
                "- We could of closed, and did not",
                "could of",
                "could have",
            ),
            (
                "- Served more then 80 guests",
                "more then 80",
                "more than 80",
            ),
            (
                "- Worked as project manger for two years",
                "project manger",
                "project manager",
            ),
            (
                "- Gave good costumer service",
                "costumer service",
                "customer service",
            ),
            ("- Had to asses each patient", "to asses", "to assess"),
            ("- In this role i was the only cook", "i was", "I was"),
            (
                "- Trained a apprentice each year",
                "a apprentice",
                "an apprentice",
            ),
            ("- Ran an busy kitchen", "an busy", "a busy"),
            (
                "- Was responsible of stock",
                "responsible of",
                "responsible for",
            ),
            ("- Has wrote two menus", "Has wrote", "Has written"),
        ] {
            assert_eq!(pairs(&slips(line).grammar), [(written, meant)], "{line}");
        }
    }

    #[test]
    fn right_grammar_is_left_alone() {
        for line in [
            "- It could of course be done in an hour",
            "- Wrote a user guide, a European survey, a one-page plan and a useful tool",
            "- Inserted a urinary catheter, took a urine sample and booked a uterine scan",
            "- Won a unanimous vote, fitted a unidirectional valve and drew a unimodal curve",
            "- Kept an unimportant file and did an onerous task in an upright chair",
            "- Ran a unique unit, an unidentified sample, and an uninterrupted service",
            "- Led an honest review at a hotel and an hotel",
            "- Checked form i and part i of the file, and graded A and B stock",
            "- Trained first, then more staff, and then left",
            "- Earned an MBA, an NVQ and a UX award",
        ] {
            assert_eq!(pairs(&slips(line).grammar), [], "{line}");
        }
    }

    #[test]
    fn certain_misspellings_are_not_words() {
        let words: Vec<&str> = CERTAIN
            .iter()
            .map(|(wrong, _)| *wrong)
            .filter(|wrong| crate::dictionary::is_listed(wrong))
            .collect();
        assert_eq!(words, Vec::<&str>::new());
        for (wrong, right) in CERTAIN {
            assert_eq!(fold(wrong), *wrong);
            assert!(right.split(' ').all(is_known), "{right}");
        }
    }

    fn questioned(points: &str) -> Vec<String> {
        slips(points)
            .unsure
            .into_iter()
            .map(|slip| slip.written)
            .collect()
    }

    #[test]
    fn parts_of_links_and_names_are_not_questioned() {
        for name in [
            "custoemr@shop.com",
            "ana@custoemr",
            "www/custoemr",
            "custoemr/list",
            "a_custoemr",
            "custoemr_a",
            "custoemr.io",
            "io.custoemr",
            "a\\custoemr",
            "custoemr\\a",
            "#custoemr",
            "+custoemr",
            "custoemr2",
            "2custoemr",
            "pre-custoemr",
            "custoemr-led",
            "custoemr&co",
            "Custoemr",
            "CUSTOEMR",
            "custoeMr",
        ] {
            assert_eq!(
                questioned(&format!("- Served each {name} and the team")),
                Vec::<String>::new(),
                "{name}"
            );
        }
        for plain in [
            "custoemr",
            "custoemr.",
            "custoemr, and",
            "(custoemr)",
            "custoemr:",
        ] {
            assert_eq!(
                questioned(&format!("- Served each {plain}")),
                ["custoemr"],
                "{plain}"
            );
        }
    }

    #[test]
    fn only_running_text_is_questioned() {
        assert_eq!(questioned("- Served custoemr"), Vec::<String>::new());
        let in_section = |heading: &str| {
            let cv = from_text(&format!(
                "Ana Ruiz\n\n{heading}\nServed each custoemr and the team"
            ))
            .unwrap();
            find(&Document::new(&cv, 2026), &[]).unsure.len()
        };
        for (heading, count) in [
            ("Summary", 1),
            ("Education", 1),
            ("Skills", 0),
            ("Languages", 0),
            ("Publications", 0),
            ("Contact", 0),
        ] {
            assert_eq!(in_section(heading), count, "{heading}");
        }
    }

    #[test]
    fn a_first_word_is_questioned_only_when_it_looks_like_a_verb() {
        assert_eq!(questioned("- Orgainzed the rota"), ["Orgainzed"]);
        for line in [
            "Orgainzed the rota each week",
            "- Orgainzed Crime Unit, London",
            "- Custoemr service at the front desk",
            "- Hleped the team each day",
            "- ORGAINZED the rota each week",
            "- We Orgainzed the rota each week",
        ] {
            assert_eq!(questioned(line), Vec::<String>::new(), "{line}");
        }
    }

    #[test]
    fn a_line_in_another_language_is_told_from_one_with_slips() {
        // Without small words to go by, two unknown words in nine long ones are slips, and in
        // eight the line is foreign. With small words of English, all of them are slips.
        let nine = "- served custoemr after custoemrs while cleaned kitchen tables today";
        assert_eq!(questioned(nine), ["custoemr", "custoemrs"]);
        let eight = nine.replace(" today", "");
        assert_eq!(questioned(&eight), Vec::<String>::new());
        assert_eq!(
            questioned(&format!("{eight} and")),
            ["custoemr", "custoemrs"]
        );
        assert_eq!(
            questioned("- Served custoemrs and claened kitchin floors"),
            ["custoemrs", "claened", "kitchin"]
        );
        // As many small words of English as of another language is still English.
        assert_eq!(
            questioned("- Served custoemr at Casa de la Playa in town"),
            ["custoemr"]
        );
        assert_eq!(
            questioned("- Served custoemr at Casa de la Playa"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_number_of_lookups_is_limited() {
        let cv = from_text("Ana Ruiz\n\nExperience\n- Served custoemr after kitchin work").unwrap();
        let document = Document::new(&cv, 2026);
        let item = &document.items[1];
        let count = |mut left: usize| {
            let mut slips = Slips::default();
            words(
                item,
                &tokens(&item.text),
                false,
                &HashSet::new(),
                &mut left,
                &mut slips,
            );
            (slips.unsure.len(), left)
        };
        assert_eq!((count(0), count(1), count(5)), ((0, 0), (1, 0), (2, 3)));
    }

    #[test]
    fn misspellings_that_are_surnames_are_asked_about() {
        for (wrong, right) in ALSO_NAMES {
            assert!(!CERTAIN.iter().any(|(certain, _)| certain == wrong));
            let small = slips(&format!("- Worked with {wrong} team all week"));
            assert_eq!(pairs(&small.unsure), [(*wrong, *right)]);
            assert_eq!(small.certain, []);
        }
        let opening = slips("- Teh team grew to 8 people");
        assert_eq!(pairs(&opening.unsure), [("Teh", "the")]);
        for name in [
            "- Reported to Mei Ling Teh each week",
            "- Teh Wei Ling trained me",
            "- Worked for WICH and Sons",
        ] {
            let slips = slips(name);
            assert_eq!((slips.unsure, slips.certain), (vec![], vec![]), "{name}");
        }
    }

    #[test]
    fn a_capitalised_word_by_the_contact_details_is_a_name() {
        let certain = |text: &str| {
            let cv = from_text(text).unwrap();
            find(&Document::new(&cv, 2026), &[]).certain.len()
        };
        let body = "\n\n\nExperience\n- Cooked lunch\n- Served guests\n- Cleaned tables\n";
        for top in [
            "Anna Freind\nana@example.com",
            "Curriculum vitae\nAnna Freind, Cook\nLeeds",
            "ANNA FREIND",
        ] {
            assert_eq!(certain(&format!("{top}{body}")), 0, "{top}");
        }
        for end in [
            "Anna Freind\nana@example.com",
            "ana@example.com\nAnna Freind",
            "Phone: 020 7946 0321\nAnna Freind",
            "Contact\nx\nx\nAnna Freind",
        ] {
            assert_eq!(certain(&format!("Ana{body}\n{end}")), 0, "{end}");
        }
        // Small letters, and lines further away, are still writing.
        assert_eq!(certain("Ana Ruiz\nI am a freind of good food"), 1);
        assert_eq!(certain(&format!("Ana{body}- Freind of the park")), 1);
    }
}
