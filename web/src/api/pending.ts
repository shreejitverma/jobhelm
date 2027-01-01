/**
 * PENDING TYPES - swap these for the generated ones at merge.
 *
 * The `sources`, `cv`, and `ai` crates own these shapes and have not generated them yet.
 * Each one is what `docs/DESIGN.md` implies, and the comments mark what was assumed.
 * When `src/api/generated/<Name>.ts` exists, delete the type here and add it to `types.ts`.
 * Nothing else in the app declares an API shape.
 */

/** sources: a board in the starter list. Assumed: `key` can be posted to `/boards` as its `url`. */
export type CatalogEntry = {
  /** Such as `greenhouse:acme`. */
  key: string;
  company: string;
  /** Kinds of work it often has, such as `Nursing`. */
  fields: string[];
};

/** cv: how much a finding matters. Assumed names. */
export type Severity = "high" | "medium" | "low";

/** cv: one thing to improve. */
export type CvFinding = {
  severity: Severity;
  message: string;
  /** What to do about it. */
  fix: string;
  /** Where in the CV, such as `Work history`; null when it is about the whole CV. */
  location: string | null;
};

/** cv: the result of the checks. */
export type CvReview = {
  /** From 0 to 100. */
  score: number;
  /** The parts that add up to the score. Assumed: DESIGN.md names only the score. */
  breakdown: { name: string; points: number; max: number }[];
  findings: CvFinding[];
  /** Words in both the job description and the CV; empty without a job. */
  matched: string[];
  /** Words in the job description that the CV lacks; empty without a job. */
  missing: string[];
};

/** ai: suggested changes to a CV. Assumed: DESIGN.md names the type but not its fields. */
export type CvAdvice = {
  summary: string;
  edits: {
    before: string;
    after: string;
    reason: string;
    /** Exact parts of `after` that the CV does not state, for the user to check. */
    check: string[];
  }[];
  /** Things the job asks for that the CV does not show. */
  gaps: string[];
};
