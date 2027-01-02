//! The words that tell apart, in a job text, what is asked of the person from the rest.

/// What the lines under a heading of a job text are about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// Before the first heading: most often about the employer.
    Opening,
    Required,
    Preferred,
    Work,
    /// Pay, benefits, the company, and the law: nothing here is asked of the person.
    Ignored,
}

/// Words in a heading that tell what follows, the surest first.
#[rustfmt::skip]
pub(super) const PARTS: &[(Part, &[&str])] = &[
    (
        Part::Preferred,
        &[
            "nice to have", "nice-to-have", "preferred", "desirable", "desired", "bonus",
            "good to have", "a plus", "pluses", "advantageous", "ideally", "it would be great",
            "extra credit", "beneficial", "optional", "stand out", "even better", "not required",
        ],
    ),
    (
        Part::Ignored,
        &[
            "benefit", "we offer", "perks", "about us", "about the company", "about our company",
            "who we are", "our company", "our values", "our mission", "our story", "our commitment",
            "our global", "compensation", "salary", "pay range", "pay transparency", "base pay",
            "pay rate", "total rewards", "equal opportunit", "equal employment", "diversity",
            "inclusion", "belonging", "accommodation", "how to apply", "to apply", "you'll get",
            "you will get", "you'll receive", "why join", "why work", "why you", "why us",
            "our culture", "life at", "privacy", "reward", "in it for you", "application process",
            "hiring process", "interview process", "recruitment process", "scam", "fraud",
            "protecting yourself", "export control", "itar requirement", "disclaimer",
            "legal notice", "eeo", "e-verify", "work authorization", "physical requirement",
            "physical demand", "working conditions", "work environment", "location", "schedule",
            "additional information", "important information", "a note on", "covid", "vaccin",
            "background check", "next steps", "statement", "candidate use", "use of ai", "use of genai",
            "ai tools", "deadline", "equity",
        ],
    ),
    (
        Part::Required,
        &[
            "requirement", "required", "qualification", "essential", "must have", "must-have",
            "you need", "you'll need", "you will need", "who you are", "about you", "you have",
            "you'll have", "your profile", "your experience", "your background", "skill",
            "looking for", "experience", "you bring", "you'll bring", "you will bring",
            "person specification", "minimum", "ideal candidate", "criteria", "a good fit",
            "great fit", "right fit", "the fit", "credentials", "competenc", "expertise",
            "education", "knowledge", "abilities", "what it takes", "seeking", "candidate",
            "to succeed", "to be successful", "you might", "you may", "you are", "you're",
        ],
    ),
    (
        Part::Work,
        &[
            "responsibilit", "duties", "the role", "you'll do", "you will do", "you will", "you'll",
            "job description", "your role", "day to day", "day-to-day", "the job", "key tasks",
            "overview", "summary", "the position", "the opportunity", "this position", "this role",
            "in this", "accountabilit", "your impact", "the work", "scope", "a typical day",
            "deliverables", "focus areas", "objectives",
        ],
    ),
];

/// Words in a sentence that show it is not about what the person can do.
#[rustfmt::skip]
pub(super) const ASIDE: &[&str] = &[
    "equal opportunity", "equal employment", "regardless of", "without regard to",
    "protected veteran", "accommodation", "privacy policy", "privacy notice", "by applying",
    "by submitting", "we offer", "we provide", "we are proud", "proud to", "401(k)", "401k",
    "health insurance", "dental", "parental leave", "paid time off", "vacation", "stock option",
    "equity grant", "base salary", "salary range", "pay range", "compensation", "per hour",
    "annual", "bonus eligib", "nyse", "nasdaq", "scam", "phishing", "recruitment process",
    "recruiting process", "hiring process", "interview process", "e-verify", "background check",
    "drug test", "drug screen", "criminal", "u.s. person", "us person", "export control",
    "work authorization", "sponsorship", "visa", "our mission", "our values", "our culture",
    "founded in", "headquartered", "time zone", "timezone", "http://", "https://", "www.", "@",
    "#li", "fair chance", "applicants", "offers of employment", "is a leading", "is the leading",
    "years old", "learn more", "our investors", "backed by", "committed to",
    "reasonable adjustment", "use of genai", "use of ai tools", "convicted", "export administration", "export regulation", "permanent resident", "text messag", "reply stop", "message frequency", "data rates",
];

/// Words that ask for something even in the opening, which is otherwise about the employer.
#[rustfmt::skip]
pub(super) const ASKING: &[&str] = &[
    "is essential", "is required", "are required", "must have", "is a must", "is a plus",
    "is preferred", "you have experience", "you will need", "you should have",
    "should have experience", "experience managing", "fluent in", "licensed in",
];

/// Words that ask for something in running text, before the thing itself.
#[rustfmt::skip]
pub(super) const CUES: &[&str] = &[
    "experience with", "experience of", "experience in", "experience using",
    "experience working with", "experience working in", "experience performing",
    "experience conducting", "experience operating", "knowledge of", "understanding of",
    "proficiency in", "proficiency with", "proficient in", "proficient with", "proficient at",
    "skilled in", "skilled at", "skills in", "familiar with", "familiarity with", "trained in",
    "training in", "qualified in", "certified in", "certification in", "background in",
    "expertise in", "competent in", "confident with", "comfortable with", "ability to use",
    "fluency in", "fluent in", "expert in",
];

/// Words that ask for a broad thing.
#[rustfmt::skip]
pub(super) const BROAD_CUES: &[&str] = &[
    "years in", "years of", "year of", "ability to", "must know", "must have", "fluent", "strong",
    "excellent", "proven", "essential", "skills:", "skills such as", "requirements:",
    "working knowledge",
];

/// Words before a list of teams and people, and not of skills.
#[rustfmt::skip]
pub(super) const TEAMWORK: &[&str] = &[
    "collaborate with", "collaborating with", "collaboration with", "collaborates with",
    "work closely with", "working closely with", "works closely with", "cross-functionally with",
    "partner with", "partnering with", "partners with", "partner across", "partner closely with",
    "liaise with", "coordinate with", "coordination with", "coordinating with", "report to",
    "reporting to", "reports to", "alongside", "business partner to", "partnership with",
    "teams including", "teams such as", "support to", "work with our", "join our", "join the",
];

/// Words that end a named thing.
#[rustfmt::skip]
pub(super) const ENDS: &[&str] = &[
    "for", "to", "in", "at", "is", "are", "that", "which", "who", "including", "within", "on",
    "from", "by", "as", "when", "while", "will", "would", "be", "preferred", "required",
    "desirable", "essential", "plus", "a", "an", "the", "you", "we", "our", "your", "etc",
    "through", "across", "because", "using", "with", "if", "under", "such", "similar", "equivalent",
    "related", "of", "how", "what", "their", "its", "this", "these", "those", "like", "e.g", "i.e",
    "into", "between", "against", "around", "over", "about", "where", "whether", "up", "can", "may",
    "must", "should", "have", "has", "not", "than", "them", "they", "it", "but", "both", "either",
];

/// Last words of a phrase that names something a person can do. A phrase without one of them
/// is most often only a description, such as "different types" or "senior leaders".
#[rustfmt::skip]
pub(super) const SKILL_NOUNS: &[&str] = &[
    "accounting", "administration", "analysis", "analytics", "animation", "architecture",
    "assembly", "auditing", "automation", "billing", "bookkeeping", "budgeting", "calibration",
    "care", "catering", "coaching", "coding", "compliance", "construction", "cooking",
    "copywriting", "counseling", "counselling", "curriculum", "design", "development",
    "diagnostics", "dispatch", "distribution", "drafting", "economics", "editing", "electronics",
    "embroidery", "engineering", "estimating", "evaluation", "fabrication", "farming", "filming",
    "finishing", "forecasting", "framing", "fundraising", "gardening", "governance", "grooming",
    "handling", "hygiene", "imaging", "infrastructure", "inspection", "installation",
    "instrumentation", "integration", "journalism", "landscaping", "law", "lending", "licensing",
    "logistics", "maintenance", "management", "manufacturing", "marketing", "mathematics",
    "mechanics", "merchandising", "modeling", "modelling", "monitoring", "nursing", "operations",
    "optics", "optimization", "optimisation", "packaging", "painting", "photography", "physics",
    "planning", "printing", "procurement", "production", "programming", "propulsion", "publishing",
    "radiography", "recruiting", "refrigeration", "regulations", "rehabilitation", "remediation",
    "repair", "reporting", "research", "restoration", "robotics", "safety", "sales", "sampling",
    "scheduling", "sewing", "simulation", "sourcing", "standards", "statistics", "storytelling",
    "styling", "surveying", "tailoring", "taxation", "teaching", "testing", "therapy", "tooling",
    "training", "translation", "troubleshooting", "tutoring", "underwriting", "validation",
    "ventilation", "videography", "welding", "wiring", "woodworking", "writing",
];

/// Words that say nothing on their own, or only praise. They are cut from the ends of a phrase.
#[rustfmt::skip]
pub(super) const VAGUE: &[&str] = &[
    "strong", "excellent", "good", "great", "proven", "solid", "deep", "basic", "advanced",
    "relevant", "similar", "various", "other", "modern", "new", "best", "high", "high-quality",
    "fast-paced", "working", "work", "environment", "environments", "team", "teams", "people",
    "role", "roles", "tools", "tool", "systems", "system", "software", "practices", "practice",
    "principles", "concepts", "industry", "field", "sector", "setting", "settings", "area", "areas",
    "position", "company", "business", "customers", "clients", "experience", "skills", "skill",
    "knowledge", "understanding", "ability", "years", "year", "least", "minimum", "one", "two",
    "three", "more", "all", "some", "any", "same", "own", "day", "products", "services", "things",
    "processes", "process", "methods", "techniques", "equipment", "related", "complex", "different",
    "multiple", "general", "overall", "effective", "successful", "hands", "hands-on",
    "professional", "technical", "common", "key", "core", "global", "large", "cross-functional",
    "internal", "external", "day-to-day", "end-to-end", "strategic", "high-volume", "daily",
    "ongoing", "assigned", "appropriate", "necessary", "previous", "prior", "current", "first",
    "demonstrated", "practical", "working", "extensive", "significant", "level", "senior",
    "applicable", "regulated",
];

/// A phrase that is only one of these after trimming is too broad to compare.
#[rustfmt::skip]
pub(super) const TOO_BROAD: &[&str] = &[
    "analysis", "care", "design", "development", "engineering", "evaluation", "handling",
    "infrastructure", "integration", "law", "management", "mathematics", "monitoring", "operations",
    "planning", "production", "regulations", "reporting", "research", "safety", "sales",
    "standards", "testing", "training", "writing", "administration", "automation", "governance",
    "distribution", "optimization", "optimisation", "marketing", "scheduling", "sourcing",
    "coaching",
];

/// Fields of study, looked for after a degree.
#[rustfmt::skip]
pub(crate) const FIELDS: &[&str] = &[
    "accounting", "actuarial science", "aerospace engineering", "agriculture", "agronomy",
    "anthropology", "architecture", "biochemistry", "bioengineering", "bioinformatics", "biology",
    "biomedical engineering", "biostatistics", "business", "business administration",
    "chemical engineering", "chemistry", "civil engineering", "communication", "communications",
    "computer engineering", "computer science", "construction management", "counseling",
    "culinary arts", "cybersecurity", "data science", "design", "economics", "education",
    "electrical engineering", "electronics", "engineering", "english", "environmental science",
    "epidemiology", "fashion design", "film", "finance", "fine arts", "food science", "genetics",
    "graphic design", "health administration", "healthcare administration", "history",
    "hospitality", "hospitality management", "human resources", "industrial design",
    "industrial engineering", "information systems", "information technology",
    "international development", "international relations", "journalism", "law", "life sciences",
    "linguistics", "logistics", "manufacturing engineering", "marketing", "materials science",
    "mathematics", "math", "maths", "mechanical engineering", "mechatronics", "microbiology",
    "molecular biology", "neuroscience", "nursing", "nutrition", "operations research", "pharmacy",
    "philosophy", "physics", "political science", "psychology", "public administration",
    "public health", "public policy", "robotics", "social work", "sociology",
    "software engineering", "special education", "statistics", "supply chain",
    "supply chain management", "systems engineering",
];

/// Kinds of engineering, in a list that says "engineering" once at the end.
#[rustfmt::skip]
pub(super) const BRANCHES: &[&str] = &[
    "aerospace", "biomedical", "chemical", "civil", "computer", "electrical", "electronics",
    "environmental", "industrial", "manufacturing", "materials", "mechanical", "software",
    "structural", "systems",
];

/// Capitals that are not something a person has: places, times, money, and office talk.
#[rustfmt::skip]
pub(super) const NOT_SKILLS: &[&str] = &[
    "DOT", "DUI", "DWI", "PBC", "DHS", "USMC", "SCI", "BOGOF", "BOGO", "SSN", "DOB", "PHI", "PII",
    "USA", "UAE", "NYC", "EMEA", "APAC", "LATAM", "ANZ", "GCC", "NATO", "EST", "EDT", "CST", "CDT",
    "MST", "MDT", "PST", "PDT", "CET", "CEST", "EET", "EEST", "WET", "GMT", "BST", "UTC", "IST",
    "SGT", "JST", "AEST", "AEDT", "USD", "GBP", "EUR", "CAD", "AUD", "INR", "OTE", "PTO", "RSU",
    "RSUS", "ESPP", "HSA", "FSA", "401K", "FAQ", "FAQS", "EEO", "EEOC", "EOE", "ADA", "ASAP", "TBC",
    "TBD", "ETC", "N/A", "LGBTQ", "LGBTQIA", "LGBT", "COVID", "COVID-19", "CEO", "CTO", "CFO",
    "COO", "CMO", "CPO", "CRO", "SVP", "EVP", "PDF", "KPI", "KPIS", "OKR", "OKRS", "SLA", "SLAS",
    "ROI", "B2B", "B2C", "D2C", "DTC", "SMB", "SMBS", "SME", "SMES", "NDA", "NDAS", "DEI", "DEIB",
    "ERG", "ERGS", "NYSE", "NASDAQ", "LLC", "INC", "LTD", "PLC", "VIP", "STEM", "GPA", "PQE", "WFH",
    "MVP", "POC", "POCS", "FTE", "FTES", "YOE", "HQ", "AND", "NOT", "MUST", "ONLY", "ALL", "ANY",
    "PLEASE", "THE", "FOR", "WITH", "YOU", "ARE", "WILL", "THIS", "NEW", "NOW", "WHY", "WHO",
    "WHAT", "HOW", "PRN", "DNA", "RNA", "TV", "CV", "FDA's", "R&D", "Q&A", "G&A", "S&P", "P&L",
    "P&LS", "AM/PM", "MON", "FRI", "SAT", "SUN", "24/7", "MON-FRI", "SMS", "STOP", "START", "HELP", "YES", "CPRA",
];
