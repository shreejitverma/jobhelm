import type { Job, Level, Workplace } from "../api/types.ts";
import { addDays, today } from "../lib/format.ts";

/** Invented employers. None of them exist, and every address ends in `.example`. */
export type Employer = {
  key: string;
  name: string;
  fields: string[];
  /** True for the boards the demo already watches. */
  watched: boolean;
};

export const EMPLOYERS: Employer[] = [
  {
    key: "workable:harbourlight",
    name: "Harbourlight Hospitals",
    fields: ["Nursing", "Health care"],
    watched: true,
  },
  {
    key: "smartrecruiters:fernbrook",
    name: "Fernbrook Schools",
    fields: ["Teaching", "School support"],
    watched: true,
  },
  {
    key: "workable:copperline",
    name: "Copperline Electric",
    fields: ["Electrical", "Trades"],
    watched: true,
  },
  {
    key: "greenhouse:tallgrass",
    name: "Tallgrass Insights",
    fields: ["Data and analysis", "Finance"],
    watched: true,
  },
  {
    key: "lever:mothlantern",
    name: "Moth and Lantern",
    fields: ["Design", "Marketing"],
    watched: true,
  },
  {
    key: "ashby:quillstone",
    name: "Quillstone Software",
    fields: ["Software", "Design"],
    watched: true,
  },
  {
    key: "recruitee:larkspur",
    name: "Larkspur Home Care",
    fields: ["Care work", "Nursing"],
    watched: true,
  },
  {
    key: "smartrecruiters:oakmere",
    name: "Oakmere City Council",
    fields: ["Public service", "Administration"],
    watched: true,
  },
  {
    key: "greenhouse:pebblewick",
    name: "Pebblewick Learning",
    fields: ["Teaching", "Design"],
    watched: true,
  },
  { key: "remotive", name: "Remotive", fields: ["Remote jobs"], watched: true },
  {
    key: "greenhouse:northquay",
    name: "Northquay Energy",
    fields: ["Electrical", "Engineering"],
    watched: false,
  },
  {
    key: "lever:brindlebee",
    name: "Brindlebee Foods",
    fields: ["Hospitality", "Retail"],
    watched: false,
  },
  {
    key: "workable:saltmarsh",
    name: "Saltmarsh Logistics",
    fields: ["Driving", "Warehouse"],
    watched: false,
  },
  {
    key: "ashby:cloverfield-bank",
    name: "Cloverhythe Bank",
    fields: ["Finance", "Customer service"],
    watched: false,
  },
  {
    key: "recruitee:wrenhouse",
    name: "Wrenhouse Hotels",
    fields: ["Hospitality", "Customer service"],
    watched: false,
  },
  {
    key: "greenhouse:tidewell",
    name: "Tidewell Research",
    fields: ["Science", "Data and analysis"],
    watched: false,
  },
  {
    key: "smartrecruiters:ivorygate",
    name: "Ivorygate Museums",
    fields: ["Arts and culture", "Customer service"],
    watched: false,
  },
];

const SERVICES: Record<string, string> = {
  greenhouse: "Greenhouse",
  lever: "Lever",
  ashby: "Ashby",
  workable: "Workable",
  smartrecruiters: "SmartRecruiters",
  recruitee: "Recruitee",
  remotive: "Remotive",
};

/** What the server adds about a board: its service, and whether it is a feed of many employers. */
export function rulesOf(key: string): { service: string; is_feed: boolean } {
  const kind = key.split(":", 1)[0] ?? key;
  return { service: SERVICES[kind] ?? kind, is_feed: !key.includes(":") };
}

const ABOUT = {
  nurse: `You will look after patients on a busy, friendly ward, and work closely with doctors, therapists, and families.

What you will do
- Plan and give care for a group of patients on each shift
- Give medication safely and keep clear records
- Support students and new colleagues
- Speak up when something does not look right

What we need
- A current nursing registration
- Good communication, and calm under pressure
- Experience with electronic patient records is helpful, not required

What you get
- Set shift patterns, shared six weeks ahead
- Paid training time and a named mentor for your first six months`,
  teacher: `We are a welcoming school with a strong support team. You will have your own class and a teaching assistant.

What you will do
- Plan and teach lessons that every child can join in
- Track progress and share it with families
- Take part in one after-school club each week

What we need
- A teaching qualification
- Experience with assessment and classroom management
- Patience, good humour, and clear communication

Newly qualified teachers are welcome. You will get a lighter timetable and weekly time with a mentor.`,
  electrician: `You will install and test electrical systems in homes, schools, and small businesses across the region.

What you will do
- First and second fix wiring, fuse boards, and lighting
- Inspection and testing, with clear paperwork
- Fault finding, and explaining the fix to customers

What we need
- A recognised electrical qualification
- A full driving licence
- Safe working habits and pride in a tidy job

What you get
- Van, tools, phone, and paid overtime
- Support to gain your testing certificate`,
  analyst: `You will help teams make better decisions by turning messy data into clear answers.

What you will do
- Build and look after dashboards that people use every week
- Write SQL to answer questions about customers and costs
- Explain what the numbers mean, and what they do not

What we need
- Good SQL and spreadsheets
- Clear writing and communication
- Python or a similar language is helpful, not required

We welcome people changing career. Tell us about a time you used data to solve a real problem.`,
  designer: `You will design clear, useful things with a small team that cares about the details.

What you will do
- Turn rough ideas into sketches, prototypes, and finished screens
- Talk to the people who use our work, and test early
- Keep our design system tidy and easy to use

What we need
- A portfolio with two or three projects, and what you learned
- Good knowledge of Figma
- An eye for accessibility

Please do not send free work. We will talk through something you have already made.`,
  engineer: `You will build and run software that small companies rely on every day.

What you will do
- Build features from first idea to live, with a designer and a product manager
- Write tests, and review code with care
- Take a turn helping customers, about one week in eight

What we need
- Experience with TypeScript, Rust, or a similar language
- Comfort with SQL and web services
- Clear writing, because much of our work is written down

We do one short call, one paired session on real code, and one chat with the team.`,
  graduate: `This is a first job for people who have just finished college or university, or who are starting again.

What you will do
- Spend four months in each of three teams
- Work on real projects with a mentor beside you
- Meet every two weeks with others who started with you

What we need
- Curiosity, and proof that you finish what you start
- No experience needed. Tell us about study, volunteering, caring, or paid work

Any subject is fine. We read every application ourselves.`,
  care: `You will help people live well in their own homes, with enough time for each visit.

What you will do
- Help with washing, dressing, meals, and medication
- Keep short, clear notes after each visit
- Work with families and nurses

What we need
- Kindness and reliability
- A driving licence is helpful, not required

Full training is paid. Many of our best carers came from shops, kitchens, and offices.`,
  office: `You will be the person who keeps things moving for the team and the public.

What you will do
- Answer questions by phone, email, and in person
- Keep records up to date and arrange meetings
- Spot what could work better, and help to change it

What we need
- Good organisation and communication
- Comfort with spreadsheets and shared calendars

Flexible hours are possible. Tell us what you need.`,
} as const;

type Kind = keyof typeof ABOUT;

/** Some employers say what they pay, and some do not. */
const PAY: Partial<Record<Kind, string>> = {
  nurse: "£31,000 to £38,000 per year",
  care: "£12.90 an hour",
  electrician: "£19 to £23 per hour",
};
type Row = [
  employer: string,
  title: string,
  kind: Kind,
  level: Level | null,
  workplace: Workplace | null,
  place: string,
  daysAgo: number | null,
  state?: "closed" | "hidden",
];

const ROWS: Row[] = [
  ["harbourlight", "Ward nurse, surgery", "nurse", "mid", "on_site", "Bristol", 0],
  ["tallgrass", "Junior data analyst", "analyst", "entry", "hybrid", "Manchester", 0],
  ["fernbrook", "Primary school teacher", "teacher", "mid", "on_site", "Leeds", 1],
  ["copperline", "Electrician", "electrician", "mid", "on_site", "Sheffield and nearby", 1],
  ["quillstone", "Software engineer", "engineer", "mid", "remote", "Anywhere in Europe", 1],
  ["mothlantern", "Brand designer", "designer", "mid", "hybrid", "Glasgow", 2],
  ["oakmere", "Graduate trainee, city services", "graduate", "entry", "hybrid", "Oakmere", 2],
  ["larkspur", "Home care assistant", "care", "entry", "on_site", "Cardiff", 2],
  ["pebblewick", "Learning designer", "designer", "mid", "remote", "Remote, UK", 3],
  ["harbourlight", "Newly qualified nurse, elderly care", "nurse", "entry", "on_site", "Bath", 3],
  ["tallgrass", "Operations analyst", "analyst", "mid", "hybrid", "Manchester", 3],
  ["quillstone", "Graduate software engineer", "graduate", "entry", "hybrid", "Edinburgh", 4],
  ["copperline", "Apprentice electrician", "electrician", "entry", "on_site", "Rotherham", 4],
  ["fernbrook", "Science teacher", "teacher", "mid", "on_site", "York", 5],
  ["mothlantern", "Design intern, summer", "designer", "intern", "on_site", "Glasgow", 5],
  ["oakmere", "Business support officer", "office", "entry", "hybrid", "Oakmere", 6],
  ["harbourlight", "Senior nurse, emergency care", "nurse", "senior", "on_site", "Bristol", 6],
  ["pebblewick", "Curriculum writer, maths", "teacher", "mid", "remote", "Remote, UK", 6],
  ["tallgrass", "Senior data analyst", "analyst", "senior", "remote", "Remote, UK", 8],
  ["quillstone", "Product designer", "designer", "senior", "remote", "Anywhere in Europe", 8],
  ["larkspur", "Community nurse", "nurse", "mid", "on_site", "Swansea", 9],
  [
    "copperline",
    "Maintenance electrician, schools",
    "electrician",
    "mid",
    "on_site",
    "Doncaster",
    9,
  ],
  ["fernbrook", "Teaching assistant", "teacher", "entry", "on_site", "Leeds", 10],
  ["oakmere", "Data and insight officer", "analyst", "mid", "hybrid", "Oakmere", 11],
  ["quillstone", "Customer support specialist", "office", "entry", "remote", "Remote, UK", 12],
  ["harbourlight", "Ward manager", "nurse", "lead", "on_site", "Bath", 12],
  ["larkspur", "Care coordinator", "office", "mid", "hybrid", "Cardiff", 13],
  ["mothlantern", "Studio manager", "office", "lead", "on_site", "Glasgow", 15],
  ["pebblewick", "Junior illustrator", "designer", "entry", "remote", "Remote, UK", 16],
  ["tallgrass", "Finance graduate programme", "graduate", "entry", "hybrid", "Manchester", 17],
  ["copperline", "Lead electrician, solar", "electrician", "lead", "on_site", "Leeds", 18],
  ["fernbrook", "Head of year", "teacher", "lead", "on_site", "York", 19],
  [
    "quillstone",
    "Senior software engineer, payments",
    "engineer",
    "senior",
    "remote",
    "Anywhere in Europe",
    20,
  ],
  ["oakmere", "Library assistant", "office", "entry", "on_site", "Oakmere", 21],
  ["harbourlight", "Student nurse placement", "nurse", "intern", "on_site", "Bristol", 22],
  [
    "pebblewick",
    "Software engineer, learning tools",
    "engineer",
    "mid",
    "remote",
    "Remote, UK",
    24,
  ],
  ["larkspur", "Night care assistant", "care", "entry", "on_site", "Newport", 26],
  ["tallgrass", "Reporting analyst", "analyst", "entry", "hybrid", "Manchester", 33, "closed"],
  ["fernbrook", "School office administrator", "office", "entry", "on_site", "Leeds", 35, "closed"],
  ["mothlantern", "Motion designer", "designer", "mid", "hybrid", "Glasgow", 14, "hidden"],
  [
    "quillstone",
    "Site reliability engineer",
    "engineer",
    "senior",
    "remote",
    "Anywhere in Europe",
    null,
  ],
];

/** A job from a feed: the employer is not the board, and the feed asks for credit. */
const FROM_FEED: Omit<Job, "id"> = {
  first_seen: `${addDays(today(), -7)}T07:30:00Z`,
  closed_at: null,
  hidden: false,
  application_id: null,
  source: "remotive",
  external_id: "mock-feed-1",
  company: "Inkwell and Rowe",
  title: "Bookkeeper, part time",
  url: "https://remotive.example/jobs/1",
  location: "Remote, Europe",
  workplace: "remote",
  level: "mid",
  posted_on: addDays(today(), -7),
  description: ABOUT.office,
  service: "Remotive",
  from_feed: true,
  pay: null,
  described_at: null,
  added_by_user: false,
  location_unclear: false,
  description_error: null,
};

export function makeJobs(): Job[] {
  return [...ROWS.map(toJob), { ...FROM_FEED, id: ROWS.length + 1 }];
}

function toJob(
  [slug, title, kind, level, workplace, location, daysAgo, state]: Row,
  index: number,
): Job {
  const employer = EMPLOYERS.find((each) => each.key.endsWith(`:${slug}`));
  if (!employer) throw new Error(`No mock employer called ${slug}`);
  const id = index + 1;
  const seen = `${addDays(today(), -(daysAgo ?? 4))}T07:30:00Z`;
  return {
    id,
    first_seen: seen,
    closed_at: state === "closed" ? `${addDays(today(), -3)}T07:30:00Z` : null,
    hidden: state === "hidden",
    application_id: null,
    source: employer.key,
    external_id: `mock-${id}`,
    company: employer.name,
    title,
    url: `https://${slug}.example/jobs/${id}`,
    location,
    workplace,
    level,
    posted_on: daysAgo === null ? null : addDays(today(), -daysAgo),
    description: daysAgo === null ? "" : ABOUT[kind],
    service: rulesOf(employer.key).service,
    from_feed: false,
    pay: PAY[kind] ?? null,
    described_at: null,
    added_by_user: false,
    location_unclear: false,
    description_error: null,
  };
}
