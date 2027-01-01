import type {
  Application,
  BoardStatus,
  CvAdvice,
  CvAnswer,
  FactKind,
  FactWarning,
  ImportRecord,
  Job,
  MailAccountStatus,
  MailFailure,
  Person,
  SavedCv,
  Signal,
  Stage,
  StageChange,
  Suggestion,
} from "../api/types.ts";
import { addDays, today } from "../lib/format.ts";
import { EMPLOYERS, makeJobs, rulesOf } from "./jobs.ts";

/** When it changed is worked out from its notes too, so it is not kept. */
export type StoredCv = Omit<SavedCv, "changed_at">;

export type State = {
  jobs: Job[];
  applications: Application[];
  history: Map<number, StageChange[]>;
  suggestions: Suggestion[];
  boards: BoardStatus[];
  accounts: MailAccountStatus[];
  lastSync: string | null;
  /** What the last check of the email could not read. */
  mailFailures: MailFailure[];
  cvs: StoredCv[];
  people: Person[];
  /** Reminders the user has dealt with, as `application-person`. */
  reminded: Set<string>;
  answers: Map<number, CvAnswer[]>;
  /** Words the user said are right. */
  words: string[];
  lastImport: ImportRecord | null;
  imported: number[];
};

/** A moment in the viewer's own time zone. */
const ago = (days: number, time = "09:20") =>
  new Date(`${addDays(today(), -days)}T${time}:00`).toISOString();

type Row = {
  company: string;
  role: string;
  /** Each stage it went through, and how many days ago. */
  path: [stage: Stage, daysAgo: number, byEmail?: boolean][];
  next?: [action: string, inDays: number];
  notes?: string;
};

const ROWS: Row[] = [
  {
    company: "Tallgrass Insights",
    role: "Junior data analyst",
    path: [
      ["applied", 9],
      ["assessment", 4, true],
    ],
    next: ["Finish the spreadsheet task", 0],
    notes:
      "Spoke to Imani in the hiring team. Small team, mostly in the office on Tuesdays.\nAsk about training budget.",
  },
  {
    company: "Harbourlight Hospitals",
    role: "Ward nurse, surgery",
    path: [
      ["saved", 15],
      ["applied", 13],
      ["interview", 3, true],
    ],
    next: ["Confirm the interview time", -1],
    notes: "Interview with the ward manager. Bring registration and two references.",
  },
  {
    company: "Fernbrook Schools",
    role: "Primary school teacher",
    path: [
      ["applied", 20],
      ["interview", 8, true],
      ["offer", 2, true],
    ],
    next: ["Reply to the offer", 2],
    notes: "Start date in September. Ask about the lighter timetable in the first year.",
  },
  {
    company: "Copperline Electric",
    role: "Electrician",
    path: [["applied", 6]],
    next: ["Call the office to check they have my certificates", 3],
  },
  {
    company: "Quillstone Software",
    role: "Graduate software engineer",
    path: [["applied", 18]],
  },
  { company: "Oakmere City Council", role: "Data and insight officer", path: [["applied", 23]] },
  { company: "Pebblewick Learning", role: "Learning designer", path: [["applied", 2]] },
  {
    company: "Northquay Energy",
    role: "Trainee control room operator",
    path: [
      ["applied", 25],
      ["interview", 5, true],
    ],
    next: ["Prepare three questions to ask", 4],
  },
  { company: "Moth and Lantern", role: "Brand designer", path: [["saved", 1]] },
  {
    company: "Larkspur Home Care",
    role: "Care coordinator",
    path: [["saved", 5]],
    next: ["Write the cover letter", 1],
  },
  {
    company: "Oakmere City Council",
    role: "Graduate trainee, city services",
    path: [["saved", 2]],
  },
  {
    company: "Wrenhouse Hotels",
    role: "Front desk team leader",
    path: [
      ["applied", 48],
      ["rejected", 30, true],
    ],
  },
  {
    company: "Brindlebee Foods",
    role: "Shift manager",
    path: [
      ["applied", 62],
      ["interview", 50, true],
      ["rejected", 41, true],
    ],
  },
  {
    company: "Saltmarsh Logistics",
    role: "Planning assistant",
    path: [
      ["applied", 55],
      ["assessment", 49, true],
      ["withdrawn", 44],
    ],
  },
  {
    company: "Cloverhythe Bank",
    role: "Customer adviser",
    path: [
      ["applied", 70],
      ["rejected", 58, true],
    ],
  },
  {
    company: "Ivorygate Museums",
    role: "Visitor assistant",
    path: [
      ["applied", 39],
      ["interview", 29, true],
      ["rejected", 22, true],
    ],
  },
  {
    company: "Tidewell Research",
    role: "Lab technician",
    path: [
      ["applied", 34],
      ["rejected", 27, true],
    ],
  },
  {
    company: "Fernbrook Schools",
    role: "Teaching assistant",
    path: [
      ["applied", 76],
      ["rejected", 66, true],
    ],
  },
];

const MESSAGES: {
  signal: Signal;
  company: string | null;
  name: string;
  address: string;
  subject: string;
  snippet: string;
  daysAgo: number;
  time: string;
  stage: Stage | null;
}[] = [
  {
    signal: "interview",
    company: "Copperline Electric",
    name: "Priya Nolan, Copperline Electric",
    address: "priya.nolan@copperline.example",
    subject: "Your application: can you come in next week?",
    snippet:
      "Hello,\n\nThank you for applying to be an electrician with us. We liked your experience with school buildings and would like to meet you.\n\nWould Tuesday at 10:00 or Wednesday at 14:00 suit you? It takes about 45 minutes, with a short practical test.",
    daysAgo: 0,
    time: "08:12",
    stage: "interview",
  },
  {
    signal: "rejection",
    company: "Quillstone Software",
    name: "Quillstone Software hiring team",
    address: "jobs@quillstone.example",
    subject: "An update on your application",
    snippet:
      "Hi,\n\nThank you for the time you put into your application for our graduate software engineer role. We had many strong people apply, and we will not be moving forward this time.\n\nWe open this programme again in spring and would be glad to hear from you.",
    daysAgo: 1,
    time: "15:40",
    stage: "rejected",
  },
  {
    signal: "received",
    company: "Pebblewick Learning",
    name: "Pebblewick Learning",
    address: "no-reply@pebblewick.example",
    subject: "We have your application",
    snippet:
      "Thank you for applying to be a learning designer. A real person reads every application. You will hear from us within two weeks.",
    daysAgo: 2,
    time: "11:05",
    stage: null,
  },
  {
    signal: "assessment",
    company: null,
    name: "Hiring at Oakmere",
    address: "hiring@oakmere.example",
    subject: "Next step: short online exercise",
    snippet:
      "Hello,\n\nWe would like you to complete a short online exercise. It takes about 30 minutes, and you can do it any time before Friday.\n\nIf you need more time or a different format, just reply to this email.",
    daysAgo: 2,
    time: "09:31",
    stage: "assessment",
  },
];

export const SAMPLE_CV = `ROBIN ASHDOWN
robin.ashdown@mail.example | 0113 496 0142 | Leeds

PROFILE
Care team leader moving into data work. I like finding out why something happens and showing it clearly.

WORK HISTORY
Team leader, Larkspur Home Care, 2022 to now
- Lead a team of 11 carers and plan about 240 visits a week
- Built a spreadsheet that showed missed visits by area, and cut them by 18 percent in six months
- Responsible for weekly reports to managers

Care assistant, Larkspur Home Care, 2019 to 2022
- Helped people with daily life at home and clinet visits
- Trained 6 new collegues

Shop assistant, Brindlebee Foods, 2016 to 2019
- Worked on tills and stock

EDUCATION
Certificate in data analysis, Oakmere College, 2026
- SQL, spreadsheets, and dashboards
- Recieved a merit
- Final project: bus delays in Leeds, using open data

SKILLS
Spreadsheets, SQL, clear writing, communication, planning rotas
`;

/** A claim the CV does not make, worded as JobHelm words it. */
export const fact = (kind: FactKind, text: string): FactWarning => ({
  kind,
  text,
  message: `"${text}" is not in your CV. Keep it only if it is true.`,
});

export const ADVICE: CvAdvice = {
  summary:
    "Your experience fits this job better than your CV shows. Lead with the work you did with data.",
  edits: [
    {
      original: "Responsible for weekly reports to managers",
      suggested:
        "Wrote a weekly report for 4 managers that showed visits, costs, and staff hours, and explained what had changed",
      reason:
        "The job asks for someone who can explain numbers. This says what you did and who used it.",
      warnings: [fact("number", "4"), fact("skill", "costs")],
    },
    {
      original:
        "Built a spreadsheet that showed missed visits by area, and cut them by 18 percent in six months",
      suggested:
        "Found out why visits were missed by comparing 240 visits a week by area, then cut missed visits by 18 percent in six months",
      reason: "It starts with the question you answered, which is the heart of an analyst's work.",
      warnings: [],
    },
    {
      original: "Final project: bus delays in Leeds, using open data",
      suggested:
        "Final project: used SQL to find the causes of bus delays in Leeds, and built a dashboard to show them",
      reason: "The job asks for SQL and dashboards. This shows both in one real project.",
      warnings: [fact("tool", "SQL"), fact("skill", "dashboard")],
    },
  ],
  gaps: ["Python or a similar language (the job says helpful, not required)"],
  left_out: 1,
};

export const COVER_LETTER = `Dear hiring team,

I am applying for the role because it is the work I already enjoy most: finding out why something happens, and showing it clearly.

As a team leader in home care, I plan about 240 visits a week. When visits were being missed, I built a spreadsheet that showed where and when. We changed the rota, and missed visits fell by 18 percent in six months.

I have just finished a certificate in data analysis, where I worked with SQL, spreadsheets, and dashboards. I would bring that, and ten years of explaining things calmly to people under pressure.

I would be glad to talk.

Robin Ashdown`;

export const ANSWER = `I want to work here because your team uses data to fix everyday problems. I have done that on a small scale in home care, where a simple spreadsheet helped us cut missed visits by 18 percent. I would like to do it with people I can learn from.`;

function build(row: Row, id: number, jobs: Job[]): [Application, StageChange[]] {
  const job = jobs.find((each) => each.company === row.company && each.title === row.role);
  if (job) job.application_id = id;
  const history = row.path.map(([to, daysAgo, byEmail = false], index): StageChange => {
    const before = row.path[index - 1];
    return { from: before ? before[0] : null, to, at: ago(daysAgo), by_email: byEmail };
  });
  const first = history[0];
  const last = history.at(-1);
  if (!first || !last) throw new Error("A mock application needs a path");
  const sent = row.path.find(([stage]) => stage === "applied");
  return [
    {
      id,
      created_at: first.at,
      updated_at: last.at,
      job_id: job?.id ?? null,
      company: row.company,
      role: row.role,
      url: job?.url ?? "",
      stage: last.to,
      applied_on: sent ? addDays(today(), -sent[1]) : null,
      next_action: row.next?.[0] ?? "",
      next_action_on: row.next ? addDays(today(), row.next[1]) : null,
      notes: row.notes ?? "",
      found_through: job ? (job.from_feed ? "job_board" : "employer_site") : "referral",
      worked_there_before: false,
      cv_id: null,
      cv_name: null,
    },
    history,
  ];
}

export function fullState(): State {
  const lastSync = new Date(Date.now() - 42 * 60_000).toISOString();
  const jobs = makeJobs();
  const applications: Application[] = [];
  const history = new Map<number, StageChange[]>();
  for (const [index, row] of ROWS.entries()) {
    const [application, changes] = build(row, index + 1, jobs);
    applications.push(application);
    history.set(application.id, changes);
  }
  const suggestions = MESSAGES.map(
    (message, index): Suggestion => ({
      id: index + 1,
      reply: {
        message_id: `mock-${index + 1}@mail.example`,
        account: "robin.ashdown@mail.example",
        from_name: message.name,
        from_address: message.address,
        subject: message.subject,
        snippet: message.snippet,
        received_at: ago(message.daysAgo, message.time),
        signal: message.signal,
      },
      application_id: applications.find((each) => each.company === message.company)?.id ?? null,
      proposed_stage: message.stage,
    }),
  );
  return {
    jobs,
    applications,
    history,
    suggestions,
    boards: EMPLOYERS.filter((each) => each.watched).map((each) => ({
      key: each.key,
      company: each.name,
      ...rulesOf(each.key),
      last_read: new Date(Date.now() - 3 * 3_600_000).toISOString(),
      next_read: null,
      open_jobs: jobs.filter((job) => job.source === each.key && !job.closed_at).length,
      error:
        each.key === "recruitee:larkspur"
          ? "The site took too long to answer. JobHelm will try again next time."
          : null,
      question: null,
    })),
    accounts: [
      {
        address: "robin.ashdown@mail.example",
        host: "imap.mail.example",
        port: 993,
        last_sync: lastSync,
      },
    ],
    lastSync,
    mailFailures: [],
    cvs: [
      {
        id: 1,
        name: "Robin Ashdown",
        file_name: "robin-ashdown-cv.pdf",
        text: SAMPLE_CV,
        is_main: true,
        updated_at: ago(6),
        applications: 0,
      },
    ],
    people: [
      {
        id: 1,
        name: "Imani Clarke",
        company: "Copperline Electric",
        role: "Site manager",
        known_from: "Worked together at Larkspur",
        contact: "imani.clarke@mail.example",
        notes: "",
        links: [],
        updated_at: ago(12),
      },
    ],
    reminded: new Set(),
    answers: new Map(),
    words: [],
    lastImport: null,
    imported: [],
  };
}

/** What a new user has: nothing. */
export function emptyState(): State {
  return {
    jobs: [],
    applications: [],
    history: new Map(),
    suggestions: [],
    boards: [],
    accounts: [],
    lastSync: null,
    mailFailures: [],
    cvs: [],
    people: [],
    reminded: new Set(),
    answers: new Map(),
    words: [],
    lastImport: null,
    imported: [],
  };
}
