//! Invented messages from many professions, and the traps they set.

use jobhelm_core::Signal::{self, Assessment, Interview, Offer, Other, Received, Rejection};

use super::{ALL, classify};

#[test]
fn patterns_compile() {
    for (index, pattern) in ALL.iter().enumerate() {
        assert!(pattern.compiles(), "pattern {index}");
    }
}

fn check(table: &[(Signal, &str, &str)]) {
    let wrong: Vec<String> = table
        .iter()
        .filter(|(want, subject, body)| classify(subject, body) != *want)
        .map(|(want, subject, body)| {
            format!(
                "want {want:?}, got {:?}: {subject:?} {body:?}",
                classify(subject, body)
            )
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn offers() {
    check(&[
        (
            Offer,
            "Staff Nurse, Ward 7",
            "Dear Ana,\n\nWe are delighted to offer you the post of Staff Nurse.",
        ),
        (
            Offer,
            "Good news!",
            "Following your interview, I'm pleased to offer you the role of Year 4 Teacher, starting in September.",
        ),
        (
            Other,
            "Your offer from Maplewood",
            "Please see the attached letter.",
        ),
        (Other, "Offer of employment - Electrician", ""),
        (
            Offer,
            "Accountant",
            "Please find attached your offer letter. Sign and return it by Friday.",
        ),
        (
            Other,
            "Re: Chef de partie",
            "We would like to offer you the position. Unfortunately we cannot pay for parking.",
        ),
        (
            Other,
            "Update",
            "Unfortunately the start date is fixed, but we are happy to offer you the job.",
        ),
        (
            Offer,
            "Congratulations",
            "You have been selected for the Library Assistant position.",
        ),
        (
            Offer,
            "Apprenticeship",
            "We are excited to extend an offer for our plumbing apprenticeship.",
        ),
        (
            Offer,
            "Next steps",
            "We\u{2019}d love to extend you a formal offer to join the design team.",
        ),
    ]);
}

/// Good news with a limit to it once looked like a refusal.
#[test]
fn a_refusal_next_to_good_news_is_left_to_the_user() {
    let invited = "We would like to invite you to an interview on 12 May.";
    let offered = "We are delighted to offer you the post of Electrician.";
    let sorry = "Unfortunately, your application was not successful.";
    for (want, subject, body) in [
        (
            Interview,
            "",
            format!(
                "{invited} Please note that we are unable to offer alternative interview dates."
            ),
        ),
        (
            Interview,
            "",
            format!("{invited} We are unable to offer travel expenses for this interview."),
        ),
        (
            Interview,
            "",
            format!("{invited} We cannot offer you a parking space."),
        ),
        (
            Other,
            "Offer of employment - Electrician",
            "We reserve the right to withdraw this offer at any time before you accept it."
                .to_owned(),
        ),
        (
            Offer,
            "Offer of employment - Electrician",
            format!(
                "{offered} We reserve the right to withdraw this offer at any time before you accept it."
            ),
        ),
        (
            Offer,
            "",
            format!("{offered} We may withdraw this offer if your references are not in order."),
        ),
        (
            Other,
            "",
            "I am happy to offer you a job opportunity with our client in Leeds.".to_owned(),
        ),
        (Other, "", format!("{sorry} {invited}")),
        (Other, "", format!("{sorry} {offered}")),
        (
            Other,
            "",
            format!("{sorry} Please complete the online assessment for our other vacancy."),
        ),
        (
            Other,
            "",
            format!("{offered} We have to withdraw the offer we made you for the Chef role."),
        ),
        (Rejection, "", sorry.to_owned()),
        (
            Rejection,
            "",
            "We are sorry, but we have to withdraw the offer we made you.".to_owned(),
        ),
        (
            Rejection,
            "",
            "Your offer of employment has been withdrawn.".to_owned(),
        ),
        (
            Rejection,
            "",
            "We are unable to offer you an interview for this post.".to_owned(),
        ),
        (
            Rejection,
            "",
            "We regret to inform you that your application was not taken further.".to_owned(),
        ),
        (
            Other,
            "",
            "We regret to inform you that our office is closed on Monday.".to_owned(),
        ),
    ] {
        assert_eq!(classify(subject, &body), want, "{subject}: {body}");
    }
}

/// A subject says what a message is about, and not what it says about it.
#[test]
fn a_subject_alone_never_decides() {
    check(&[
        (Other, "Re: Interview", "We chose someone else."),
        (
            Other,
            "Interview follow-up",
            "We have decided to go with a candidate who has more experience.",
        ),
        (Other, "Re: Your offer", "The role has been put on hold."),
        (Other, "Cancelled: Interview - Ana / Northmill", ""),
        (
            Other,
            "Cancelled: Interview - Ana / Northmill",
            "We would like to invite you to an interview on Monday.",
        ),
        (
            Other,
            "Interview",
            "Your interview on Monday has been cancelled.",
        ),
        (
            Other,
            "Nurse",
            "Your interview on Monday has been canceled.",
        ),
        (Other, "Thank you for applying", "We chose someone else."),
        (
            Received,
            "Application received: Interview Coordinator",
            "Thank you for applying. We have received your application.",
        ),
        (Other, "Application received: Interview Coordinator", ""),
        (
            Rejection,
            "Nurse",
            "The position you applied for has been filled.",
        ),
        (
            Rejection,
            "Nurse",
            "The role you applied for is no longer available.",
        ),
        (
            Received,
            "Nurse",
            "We have received your application. Unless you hear from us within three weeks, your application has been unsuccessful.",
        ),
        (
            Received,
            "Nurse",
            "We have received your application. We will contact shortlisted applicants by 12 May to arrange an interview.",
        ),
        (
            Received,
            "Nurse",
            "Thank you for applying. We will review your application and contact you to schedule an interview.",
        ),
    ]);
}

/// Each of these once said the opposite of what it means, or only that they have it.
#[test]
fn a_no_is_never_read_as_good_news() {
    check(&[
        (
            Other,
            "Nurse",
            "Unfortunately we will not be progressing your application to interview stage.",
        ),
        (
            Other,
            "Nurse",
            "Unfortunately you have not been invited to interview on this occasion.",
        ),
        (
            Other,
            "Nurse",
            "After a long talk we have decided not to schedule an interview.",
        ),
        (
            Other,
            "Nurse",
            "Thank you for applying. This time you won't be moving on to the next round.",
        ),
        (
            Other,
            "Interview",
            "We have decided not to schedule an interview.",
        ),
        (Other, "You have not been invited to interview", ""),
        (
            Other,
            "Analyst",
            "We are unable to progress your application as you did not complete the online assessment.",
        ),
        (
            Other,
            "Cook",
            "Unfortunately the Chef role has been filled, but we would like to invite you to an interview for the Cook role.",
        ),
        (
            Other,
            "Cook",
            "The Chef role has been filled, but we would like to invite you to an interview for the Cook role.",
        ),
        (
            Offer,
            "Cook",
            "We've selected you over other candidates and would like to offer you the job.",
        ),
        (
            Other,
            "Cook",
            "Sorry, the interviewer is unwell, so we can't go ahead with your interview tomorrow. Could we do Thursday instead?",
        ),
        (
            Other,
            "Cook",
            "The interviewer is unwell, so we can't go ahead with your interview tomorrow. Could we do Thursday instead?",
        ),
        (
            Other,
            "Acme",
            "Thank you for your interest in Acme. We regret to inform you that you do not meet the criteria for this role.",
        ),
        (
            Other,
            "Acme",
            "Thank you for your interest in Acme. We regret to inform you that another applicant has been appointed.",
        ),
        (
            Other,
            "Acme",
            "Thank you for your application. Unfortunately we will not be progressing your application.",
        ),
        (
            Other,
            "Acme",
            "Thank you for your application. We will not be progressing your application.",
        ),
        (
            Other,
            "Acme",
            "The salary is not open to change, but we are pleased to offer you the job.",
        ),
        (
            Received,
            "Acme",
            "Thank you for your application. Unfortunately, we cannot reply to every applicant.",
        ),
        (
            Received,
            "Acme",
            "Thank you for your application. Unfortunately we are unable to give individual feedback.",
        ),
        (
            Received,
            "Acme",
            "Thank you for your application. Please do not reply to this message.",
        ),
    ]);
}

/// Words of comfort after a refusal once looked like the job itself.
#[test]
fn something_else_that_is_offered_is_no_job() {
    let refused = "Unfortunately, you have not been successful for this role. However, ";
    for offered in [
        "we would like to offer you a place in our talent pool for future opportunities.",
        "we would like to offer you a place in our talent community.",
        "we are pleased to offer you a place on our waiting list for this role.",
        "we would be happy to offer you advice on your application for your next role.",
    ] {
        let both = format!("{refused}{offered}");
        assert_eq!(classify("Your application", &both), Rejection, "{offered}");
        assert_eq!(classify("News", offered), Other, "{offered}");
    }
    check(&[
        (
            Other,
            "Your application",
            "You have not been successful for the Chef role. However, we are delighted to offer you the post of Cook.",
        ),
        (
            Other,
            "Your offer",
            "We are sorry, but we have to withdraw the offer we made you.",
        ),
        (
            Other,
            "Your offer",
            "The offer we made you has been withdrawn.",
        ),
        (
            Other,
            "Courses",
            "We are happy to offer you 20% off your next job ad.",
        ),
        (
            Other,
            "Next step",
            "We would like to offer you a role play with a member of staff.",
        ),
    ]);
}

#[test]
fn rejections() {
    check(&[
        (
            Rejection,
            "Your application",
            "Thank you for interviewing with us. Unfortunately, we have decided to move forward with other candidates.",
        ),
        (
            Rejection,
            "Application for Midwife",
            "We regret to inform you that you have not been successful on this occasion.",
        ),
        (
            Rejection,
            "Update on your application",
            "After careful thought we will not be progressing your application further.",
        ),
        (
            Rejection,
            "Your application for Warehouse Operative",
            "The position has now been filled.",
        ),
        (
            Rejection,
            "Thank you for meeting us",
            "We really enjoyed our conversation, but we have chosen another candidate whose experience is closer to our needs.",
        ),
        (
            Other,
            "Interview outcome",
            "We were impressed, however we are unable to offer you the role at this time.",
        ),
        (
            Rejection,
            "Journalist, Features Desk",
            "We won't be taking your application further. We will keep your CV on file.",
        ),
        (
            Rejection,
            "Your application to Canal Press",
            "Your application was unsuccessful. Competition was strong.",
        ),
        (
            Other,
            "Re: Job offer",
            "We are sorry, but the role is no longer available.",
        ),
        (
            Rejection,
            "Chemist",
            "Your background is impressive, but it is not quite the right fit for this team.",
        ),
        (
            Rejection,
            "Application update",
            "We\u{2019}ve decided not to proceed with your application\nfor the Paralegal role.",
        ),
        (
            Rejection,
            "Application update",
            "We have decided to pursue other applicants for the Carpenter role.",
        ),
        (Other, "Your application was unsuccessful", ""),
        (
            Rejection,
            "Driver vacancy",
            "At this time, we are not moving forward with your candidacy.",
        ),
        (
            Rejection,
            "Social worker",
            "We received many applications and selected candidates whose skills more closely match the role.",
        ),
    ]);
}

#[test]
fn assessments() {
    check(&[
        (
            Assessment,
            "Your next step",
            "Please complete the online assessment within five days.",
        ),
        (Other, "Coding challenge from Lantern", ""),
        (
            Assessment,
            "Editor role",
            "We would like to invite you to take a short proofreading test.",
        ),
        (
            Assessment,
            "Finance graduate scheme",
            "We would like to invite you to our assessment centre in Leeds.",
        ),
        (
            Assessment,
            "Technical exercise",
            "Attached is a take-home exercise. Please return the take-home by Monday.",
        ),
        (
            Assessment,
            "Call centre agent",
            "The next step is a typing test. Use this link to start the typing test.",
        ),
        (
            Assessment,
            "Consultant application",
            "Please prepare the attached case study before we speak.",
        ),
        (
            Assessment,
            "Interview stage one",
            "Please record your one-way video interview before Sunday.",
        ),
    ]);
}

#[test]
fn interviews() {
    check(&[
        (Other, "Interview invitation", ""),
        (
            Interview,
            "Teaching Assistant",
            "We would like to invite you to an interview on Tuesday at 10:00.",
        ),
        (
            Interview,
            "Your application for Head Chef",
            "Could you come in for a trial shift? We'd love to arrange a trial shift this week.",
        ),
        (
            Interview,
            "Physiotherapist",
            "Are you available for a phone call to discuss your application?",
        ),
        (
            Interview,
            "Re: Plumber",
            "Thanks for applying. If you are still interested, I would like to schedule a quick call with our manager.",
        ),
        (
            Other,
            "Your interview is confirmed",
            "Room 4, second floor. If you need to reschedule, reply to this message.",
        ),
        (
            Interview,
            "Next steps",
            "Thank you for completing the assessment. We would like to move you to the final round.",
        ),
        (
            Interview,
            "Music teacher",
            "We'd like you to attend an observed lesson with Year 8.",
        ),
        (
            Interview,
            "Research Fellow",
            "The panel would like to meet you. Your interview will take place on 12 May.",
        ),
        (
            Other,
            "Change of plan",
            "We are not going ahead with the interview on Monday, so please pick another time for your interview. We will reschedule.",
        ),
        (
            Interview,
            "Receptionist",
            "We are pleased to offer you an interview for this position.",
        ),
        (
            Interview,
            "Good news",
            "You have been selected for an interview for the Receptionist position.",
        ),
    ]);
}

#[test]
fn receipts() {
    check(&[
        (Other, "Thank you for applying", ""),
        (
            Other,
            "Application received: Veterinary Nurse",
            "We will be in touch.",
        ),
        (
            Received,
            "Maplewood Care",
            "We have received your application and will review it shortly.",
        ),
        (Other, "Your application was sent to Brightwire", ""),
        (
            Received,
            "Welder",
            "Thank you for your interest in North Mill.",
        ),
        // What might happen later is not happening now.
        (
            Other,
            "Thanks for applying",
            "If your experience matches, we will invite you to an interview.",
        ),
        (
            Other,
            "We received your application",
            "Shortlisted candidates will be asked to complete an assessment.",
        ),
        (
            Other,
            "We received your application",
            "If you are selected, you may be invited to a phone interview.",
        ),
        (
            Other,
            "Application received",
            "Our hiring process usually includes a phone screen and a case study.",
        ),
        (
            Other,
            "Application received",
            "Unfortunately, we cannot reply to every applicant. If you do not hear from us within two weeks, please assume you have not been successful.",
        ),
        (
            Other,
            "Application received",
            "Should you be successful, we would be delighted to offer you a start date in May.",
        ),
        (
            Other,
            "Thank you for your application",
            "Beware of fraud: we never send an offer letter by text message.",
        ),
        (
            Other,
            "Thank you for your application",
            "We offer flexible hours and free lunch.",
        ),
    ]);
}

#[test]
fn traps() {
    check(&[
        (
            Other,
            "Your account",
            "Unfortunately, our website was down this morning.",
        ),
        (
            Other,
            "Benefits at Maplewood",
            "We offer health cover, and we offer training to everyone.",
        ),
        (
            Other,
            "Interview tips for nurses",
            "Ten interview questions and how to answer them.",
        ),
        (
            Other,
            "Ace your interview",
            "Our guide to interview techniques.",
        ),
        (
            Other,
            "Special offer for members",
            "Save on courses this week.",
        ),
        (
            Other,
            "Documents needed",
            "Please upload a copy of your licence.",
        ),
        (
            Other,
            "Risk assessment training",
            "The course covers risk assessment at work.",
        ),
        (Other, "Verification code", "Your code is 123456."),
        (
            Other,
            "How was your interview experience?",
            "Tell us in this short survey.",
        ),
        (
            Other,
            "Thank you",
            "It was a pleasure to meet you on Monday and thank you for your time at the interview.",
        ),
        (Other, "Ihre Bewerbung", "Vielen Dank, wir melden uns bald."),
        (Other, "", ""),
    ]);
}

/// Ordinary mail that once proposed a wrong stage. When it is not clear, none is.
#[test]
fn sentences_that_only_sound_like_news() {
    check(&[
        (
            Other,
            "Form",
            "Once you have filled in the form, please send it back.",
        ),
        (
            Other,
            "Update",
            "Applications have now closed and we are reviewing them.",
        ),
        (
            Other,
            "Update",
            "Applications for this role have now closed.",
        ),
        (
            Other,
            "Update",
            "The application window for this role has now closed.",
        ),
        (
            Other,
            "References",
            "We cannot proceed with your application until we receive your references.",
        ),
        (
            Other,
            "References",
            "We are unable to take your application further without a copy of your licence.",
        ),
        (
            Other,
            "Times",
            "We are happy to offer you the following times.",
        ),
        (
            Assessment,
            "Analyst",
            "You have been selected for the technical test for the Analyst role.",
        ),
        (
            Other,
            "Update",
            "We will contact shortlisted candidates to arrange an interview.",
        ),
        (
            Other,
            "Thank you for applying",
            "We will let you know whether we would like to invite you to an interview.",
        ),
        // They no longer hide what the rest of the message says.
        (
            Interview,
            "Interview",
            "We are happy to offer you the following times for an interview for the Analyst role: Monday or Tuesday.",
        ),
        (
            Interview,
            "Nurse",
            "Applications have now closed. We would like to invite you to an interview on Tuesday.",
        ),
        (
            Assessment,
            "Nurse",
            "We cannot proceed with your application until you complete the online assessment. Please complete the online assessment by Friday.",
        ),
        (
            Interview,
            "Nurse",
            "Please let us know whether you are available for an interview on Tuesday.",
        ),
        (
            Rejection,
            "Nurse",
            "Applications have now closed. Unfortunately, we will not be moving forward with your application.",
        ),
        (
            Rejection,
            "Nurse",
            "We have now appointed someone to this role.",
        ),
    ]);
}

/// Written after the patterns, to measure them: 28 of these 40 were right at first.
#[test]
#[expect(clippy::too_many_lines, reason = "one table")]
fn a_second_set() {
    check(&[
        (
            Offer,
            "Welcome to the team!",
            "Hi Sam, it's official! We'd like to offer you the Dental Hygienist role at $42 per hour.",
        ),
        (
            Other,
            "Job Offer - Forklift Driver",
            "Hi, as discussed on the phone, please see attached. Let me know if you have questions.",
        ),
        (
            Offer,
            "Contract",
            "Your contract of employment is attached. Please sign by Monday.",
        ),
        (
            Offer,
            "Great news",
            "On behalf of the school board, I am pleased to confirm our offer of the position of Art Teacher.",
        ),
        (
            Offer,
            "Bakery assistant",
            "You got the job! Can you start Monday?",
        ),
        (
            Offer,
            "Conditional offer",
            "We are pleased to make you a conditional offer of employment subject to references.",
        ),
        (
            Rejection,
            "Your recent application",
            "Although your experience is impressive, we have decided to proceed with candidates who better match our requirements.",
        ),
        (
            Rejection,
            "Application status",
            "After reviewing your application, we've decided to move in a different direction.",
        ),
        (
            Rejection,
            "Pharmacist role",
            "Sadly, on this occasion your application has not been shortlisted.",
        ),
        (
            Rejection,
            "Thank you for your time",
            "Thank you for taking the time to interview. The team has decided to go with another candidate.",
        ),
        (
            Rejection,
            "RE: Paramedic",
            "We had a very high volume of applicants and will not be inviting you to interview.",
        ),
        (
            Rejection,
            "Update",
            "I'm sorry to let you know that you were not selected for the Truck Driver position.",
        ),
        (
            Rejection,
            "Update from HR",
            "We are not able to move your application forward at this point.",
        ),
        (
            Rejection,
            "Hotel Receptionist",
            "Unfortunately you have been unsuccessful this time.",
        ),
        (
            Rejection,
            "Your application",
            "Unfortunately, we will not be moving forward.",
        ),
        (
            Rejection,
            "Bewerbung / Application",
            "We have filled this position.",
        ),
        (
            Rejection,
            "Lab technician",
            "We've chosen to move forward with someone else.",
        ),
        (
            Assessment,
            "Action required",
            "You've been invited to take the HackerRank test for Data Analyst.",
        ),
        (
            Assessment,
            "Your application to the Police Service",
            "You now need to complete a situational judgement test.",
        ),
        (
            Assessment,
            "Next stage",
            "Please find the task attached. It should take about two hours; send us your solution by Thursday.",
        ),
        (
            Other,
            "Online assessments - Graduate Scheme",
            "Log in to your account to begin.",
        ),
        (
            Assessment,
            "Copywriter",
            "As a next step we ask all candidates to do a short writing exercise, attached here.",
        ),
        (
            Interview,
            "Chat next week?",
            "Hi Lee, I came across your application for Site Foreman and would love to find a time to talk. Does Wednesday work?",
        ),
        (
            Other,
            "Invitation: Interview with Harbour School @ Mon 11 Jan 2027",
            "You have been invited to an event.",
        ),
        (
            Interview,
            "Care assistant",
            "Please come to our office at 2pm on Friday for your interview. Bring photo ID.",
        ),
        (
            Other,
            "Phone Screen - Barista",
            "Use this link to pick a slot.",
        ),
        (
            Interview,
            "Next step",
            "Our recruiter Jo will call you tomorrow at 3pm to go through your experience.",
        ),
        (
            Interview,
            "Solicitor application",
            "We were impressed with your CV and would like to meet you in person.",
        ),
        (
            Interview,
            "Your availability",
            "Can you share your availability for a 30 minute Zoom call this week?",
        ),
        (
            Other,
            "We've got your application",
            "Thanks! We'll review it and get back to you.",
        ),
        (
            Received,
            "Application for Bus Driver",
            "This is an automatic reply to confirm that your application has been received.",
        ),
        (
            Other,
            "Thanks for your interest in Canal Press",
            "Our team is reviewing applications and will contact you if there is a match.",
        ),
        (
            Received,
            "Your application",
            "Thank you for applying. Due to the high volume of applications, only shortlisted candidates will be contacted for an interview.",
        ),
        (
            Other,
            "Application confirmation",
            "If you have not heard from us in four weeks, your application has been unsuccessful.",
        ),
        (
            Other,
            "Complete your profile",
            "Add your skills to get noticed by employers.",
        ),
        (
            Other,
            "New message from recruiter",
            "You have a new message. Log in to read it.",
        ),
        (
            Other,
            "Reference request",
            "Please provide the names of two referees.",
        ),
        (
            Other,
            "Your interview expenses claim",
            "Your claim for travel costs has been paid.",
        ),
        (
            Other,
            "Background check",
            "Please complete the background check form.",
        ),
        (
            Other,
            "Withdrawal confirmed",
            "You have withdrawn your application.",
        ),
    ]);
}

/// A third set: 31 of these 40 were right at first, and the rest were `Other`.
#[test]
#[expect(clippy::too_many_lines, reason = "one table")]
fn a_third_set() {
    check(&[
        (
            Offer,
            "Your new role",
            "Hello Priya, we are over the moon to let you know that the Social Worker job is yours.",
        ),
        (
            Other,
            "Offer: Senior Carpenter",
            "Dear Tom, please review the terms below.",
        ),
        (
            Offer,
            "Graduate nurse programme",
            "It gives me great pleasure to offer you a place on our graduate nurse programme.",
        ),
        (
            Offer,
            "Museum Curator",
            "The trustees have agreed to offer you the post of Curator.",
        ),
        (
            Offer,
            "Employment contract",
            "Hi, please sign the attached employment contract and send it back.",
        ),
        (
            Rejection,
            "Your application to Kontor Nord",
            "We appreciate your interest, but we have decided to focus on other candidates for this role.",
        ),
        (
            Rejection,
            "Flight attendant",
            "Regrettably, we will not be taking you forward to the next stage.",
        ),
        (
            Rejection,
            "Application outcome",
            "It was a difficult decision, but we have offered the role to another candidate.",
        ),
        (
            Rejection,
            "Follow-up",
            "Thanks for speaking with us last week. We don't think it's the right match at this time.",
        ),
        (
            Rejection,
            "Cleaner vacancy",
            "Sorry, this vacancy has closed.",
        ),
        (
            Rejection,
            "Your application",
            "We will not be able to offer you a position on this occasion, but please apply again.",
        ),
        (
            Rejection,
            "News about your application",
            "After much deliberation, we are pursuing candidates with more hospital experience.",
        ),
        (
            Rejection,
            "Gardener",
            "You have not been chosen for an interview.",
        ),
        (
            Assessment,
            "Next steps with Lantern",
            "We'd like you to complete a short design exercise by 15 January.",
        ),
        (
            Assessment,
            "Test invitation",
            "You are invited to sit our numeracy and literacy tests on 20 January.",
        ),
        (Other, "Your Codility link", "Good luck!"),
        (
            Assessment,
            "Trainee pilot",
            "Your assessment day will take place at our training centre on 3 February.",
        ),
        (
            Assessment,
            "Translator",
            "Could you translate the attached sample as a paid test? Please send it back by Tuesday.",
        ),
        (
            Interview,
            "Meeting request",
            "Our head of nursing would like to speak with you about the Ward Manager role.",
        ),
        (
            Interview,
            "Electrician role",
            "When can you come in and meet the team?",
        ),
        (
            Interview,
            "Confirmed: Tuesday 2pm",
            "Your phone interview with Maria is confirmed.",
        ),
        (
            Interview,
            "Your application",
            "Congratulations, you have made it to the second round! Please choose a time using the link.",
        ),
        (
            Interview,
            "Re: application",
            "Hi, are you free for a quick chat on Thursday about the baker position?",
        ),
        (
            Interview,
            "Interview reschedule",
            "Something came up. Can we move our interview to Wednesday?",
        ),
        (
            Interview,
            "Journalist",
            "We were impressed by your portfolio. We would like to invite you to meet our editors.",
        ),
        (
            Other,
            "Application submitted successfully",
            "You can check the status at any time.",
        ),
        (
            Received,
            "Thank you!",
            "Thanks for applying to be a Lifeguard. Our managers read every application and will reply within ten days.",
        ),
        (
            Received,
            "Your application for Accountant",
            "We confirm receipt of your application.",
        ),
        (
            Other,
            "Thanks for applying to Brightwire",
            "If we think you are a good fit, one of our recruiters will reach out to schedule an interview.",
        ),
        (
            Other,
            "Application received",
            "Unfortunately we are not able to give individual feedback. We will contact you if you are shortlisted.",
        ),
        (
            Other,
            "Thank you for your application",
            "Next steps: our team reviews your application. Then there may be a phone interview and a skills test.",
        ),
        (Other, "Salary guide 2027", "See what accountants earn."),
        (
            Other,
            "Please update your availability",
            "Tell us which shifts you can work.",
        ),
        (
            Other,
            "Welcome to our talent community",
            "You will hear about new roles.",
        ),
        (
            Other,
            "Your recruiter has changed",
            "Your new contact is Jo Park.",
        ),
        (
            Other,
            "Confirm your email address",
            "Click the link to confirm your email address.",
        ),
        (
            Other,
            "Right to work documents",
            "Please bring your passport on your first day.",
        ),
        (
            Other,
            "Hiring manager newsletter",
            "We offer you a discount on our courses.",
        ),
        (
            Other,
            "We value your feedback",
            "How did we do? Rate our hiring process.",
        ),
        (
            Other,
            "Your application is incomplete",
            "Please finish your application before 20 January.",
        ),
    ]);
}

#[test]
fn a_closed_vacancy_and_an_offered_date_are_not_news_by_themselves() {
    check(&[
        (
            Received,
            "Update",
            "Thank you for applying. The vacancy has now closed and we are reviewing applications.",
        ),
        (
            Other,
            "Update",
            "This role has now closed and we will be in touch with shortlisted candidates next week.",
        ),
        (
            Other,
            "Update",
            "The role has closed for applications. We will contact you by Friday.",
        ),
        (
            Other,
            "Update",
            "We have now closed the vacancy and will begin shortlisting this week.",
        ),
        (
            Other,
            "Update",
            "The vacancy has now closed. We are reviewing every application.",
        ),
        (
            Other,
            "Update",
            "This job is no longer open to new applicants.",
        ),
        (
            Other,
            "Update",
            "We are pleased to offer you two dates for the next part of the process for the Analyst role.",
        ),
        (
            Other,
            "Update",
            "We are pleased to offer you the opportunity to attend an open day about the nurse role.",
        ),
        (
            Other,
            "Update",
            "We would like to offer you a place at our open day.",
        ),
        (Rejection, "Update", "Sorry, this vacancy has closed."),
        (
            Received,
            "Update",
            "We have closed this vacancy. Thank you for your interest in Maplewood.",
        ),
        (
            Rejection,
            "Update",
            "Sorry, the position is no longer available.",
        ),
        (
            Offer,
            "Update",
            "We are delighted to offer you the post of Chef, with a choice of start dates.",
        ),
        (Other, "Vacancy closed: Staff Nurse", ""),
        (
            Other,
            "Vacancy closed: Staff Nurse",
            "We will be in touch with everyone by Friday.",
        ),
    ]);
}

#[test]
fn only_an_apology_makes_a_closed_vacancy_a_rejection() {
    check(&[
        (
            Received,
            "Update",
            "Thank you for applying. The vacancy has now closed. You should hear from us within two weeks.",
        ),
        (
            Received,
            "Update",
            "Thank you for applying. The vacancy has now closed and the panel meets on Monday.",
        ),
        (
            Other,
            "Update",
            "This vacancy has now closed and applications are with the hiring manager.",
        ),
        (
            Other,
            "Update",
            "The vacancy has now closed. Please allow two weeks for a response.",
        ),
        (
            Other,
            "Update",
            "The vacancy has now closed. We are working through the applications we received.",
        ),
        (
            Other,
            "Update",
            "We are sorry for the wait. The vacancy has now closed.",
        ),
        (
            Other,
            "Update",
            "Unfortunately, the role has closed for applications, but yours is with the panel.",
        ),
        (
            Other,
            "Update",
            "The position is no longer available to new applicants.",
        ),
        (
            Rejection,
            "Update",
            "Unfortunately, the position has now closed.",
        ),
        (
            Rejection,
            "Update",
            "We are sorry to tell you that we have closed this vacancy.",
        ),
    ]);
}

#[test]
fn a_job_title_does_not_hide_an_offer() {
    check(&[
        (
            Offer,
            "Update",
            "We are delighted to offer you the post of Call Handler.",
        ),
        (
            Offer,
            "Update",
            "We are delighted to offer you the post of Assessment Officer.",
        ),
        (
            Offer,
            "Update",
            "We are delighted to offer you the position of Careers Event Manager.",
        ),
        (
            Offer,
            "Update",
            "We would like to offer you a permanent job as Workshop Supervisor.",
        ),
        (
            Offer,
            "Update",
            "We'd like to offer you the Call Handler role at $14 per hour.",
        ),
        (
            Other,
            "Update",
            "We would like to offer you a call about the Assessment Officer role.",
        ),
        (
            Other,
            "Update",
            "We would like to offer you a call about the post of Assessment Officer.",
        ),
        (
            Interview,
            "Update",
            "We are pleased to offer you an interview for the post of Call Handler.",
        ),
    ]);
}

#[test]
fn long_or_odd_text_is_handled() {
    let long = "We are reading many applications today ".repeat(5_000);
    assert_eq!(classify("Hello", &long), Other);
    assert_eq!(classify("\u{1f600}", "\u{1f600}. \u{2019}! ?"), Other);
}

#[test]
fn what_is_offered_decides_and_not_the_words_around_it() {
    check(&[
        (
            Signal::Offer,
            "Your application",
            "We are delighted to offer you the position following your interview on Monday.",
        ),
        (
            Signal::Offer,
            "Your application",
            "We are pleased to offer you the role, and our HR team will call you on Monday.",
        ),
        (
            Signal::Offer,
            "Your application",
            "We are pleased to offer you the job after your trial shift.",
        ),
        (
            Signal::Offer,
            "Your application",
            "We are delighted to offer you the nursing position following your interview.",
        ),
        (
            Signal::Offer,
            "Your application",
            "We would like to offer you a full-time position with free parking.",
        ),
        (
            Signal::Offer,
            "Your application",
            "We are delighted to offer you employment, subject to a medical assessment.",
        ),
        (
            Signal::Offer,
            "Your application",
            "You have been successful in your application for the Staff Nurse role following your interview.",
        ),
        (
            Signal::Interview,
            "Your application",
            "We are pleased to offer you a job interview next week.",
        ),
        (
            Signal::Interview,
            "Your application",
            "You have been successful in your application for the Nurse role and we would like to invite you to an interview.",
        ),
        (
            Signal::Other,
            "Hello",
            "We would like to offer you a place at our open day.",
        ),
        (
            Signal::Other,
            "Hello",
            "We are pleased to offer you free job coaching for the role.",
        ),
    ]);
}
