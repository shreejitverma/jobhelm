import { type FormEvent, useEffect, useId, useState } from "react";
import { api, isConflict, messageOf } from "../api/client.ts";
import { invalidate } from "../api/store.ts";
import type { Application, ApplicationDraft, CvInfo, FoundThrough, Stage } from "../api/types.ts";
import { formatDate, formatMoment } from "../lib/format.ts";
import { useShown } from "../lib/shown.ts";
import { ALL_STAGES, draftOf, emptyDraft, isSent, withStage } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { Button, ExternalLink, LinkButton } from "../ui/button.tsx";
import { ConfirmDialog, Dialog, useUnsaved } from "../ui/dialog.tsx";
import { Checkbox, DateField, dateProblem, SelectField, TextArea, TextField } from "../ui/form.tsx";
import { Icon } from "../ui/icons.tsx";
import { Loaded, Note, StageDot } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { Conflict, differences, type Newer } from "./conflict.tsx";
import {
  applicationsChanged,
  filledDay,
  forgetApplication,
  rememberFilledDay,
  showApplication,
  useApplications,
  useCvs,
  useHistory,
} from "./data.ts";
import { PeopleHere } from "./people.tsx";

const DATES = ["applied_on", "next_action_on"] as const;
type DateName = (typeof DATES)[number];
const CHECKED = ["company", "role", "applied_on", "url", "next_action", "next_action_on"] as const;
type Errors = Partial<Record<(typeof CHECKED)[number], string>>;

function check(draft: ApplicationDraft): Errors {
  const errors: Errors = {};
  if (!draft.company.trim()) errors.company = m.application.companyRequired;
  if (!draft.role.trim()) errors.role = m.application.roleRequired;
  if (draft.url.trim() && !/^https?:\/\/\S+$/i.test(draft.url.trim())) {
    errors.url = m.application.urlInvalid;
  }
  if (draft.next_action_on && !draft.next_action.trim()) {
    errors.next_action = m.application.nextActionRequired;
  }
  return errors;
}

function tidy(draft: ApplicationDraft): ApplicationDraft {
  return {
    ...draft,
    company: draft.company.trim(),
    role: draft.role.trim(),
    url: draft.url.trim(),
    next_action: draft.next_action.trim(),
    notes: draft.notes.trim(),
  };
}

/** What is wrong with the dates. One that was stored before is left alone. */
function checkDates(form: HTMLFormElement, draft: ApplicationDraft, start: ApplicationDraft) {
  const errors: Errors = {};
  for (const name of DATES) {
    const field = form.elements.namedItem(name);
    if (!(field instanceof HTMLInputElement)) continue;
    const isStored = draft[name] !== null && draft[name] === start[name];
    const problem = isStored ? undefined : dateProblem(field);
    if (problem) errors[name] = problem;
  }
  return errors;
}

/** The form's state: the draft, its problems, and how to send it. */
function useDraft(
  start: ApplicationDraft,
  /** The day the application was sent, when JobHelm filled it in and the user did not. */
  startFilled: string | null,
  send: (draft: ApplicationDraft, filled: string | null) => Promise<void>,
) {
  const [draft, setDraft] = useState(start);
  const [filled, setFilled] = useState(startFilled);
  const [errors, setErrors] = useState<Errors>({});
  const [failure, setFailure] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [unclear, setUnclear] = useState<readonly DateName[]>([]);
  const notify = useNotify();
  const isShown = useShown();
  /** A date that is half filled in is not in the draft, and counts as a change all the same. */
  const markUnclear = (name: DateName, isUnclear: boolean) => {
    if (unclear.includes(name) === isUnclear) return;
    setUnclear(isUnclear ? [...unclear, name] : unclear.filter((each) => each !== name));
  };
  const changed = unclear.length > 0 || Object.keys(differences(draft, start)).length > 0;

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const found = { ...check(draft), ...checkDates(event.currentTarget, draft, start) };
    setErrors(found);
    const first = CHECKED.find((name) => found[name]);
    if (first) {
      event.currentTarget.querySelector<HTMLElement>(`[name="${first}"]`)?.focus();
      return;
    }
    setBusy(true);
    setFailure(undefined);
    try {
      await send(tidy(draft), filled);
    } catch (error) {
      if (isShown.current) setFailure(messageOf(error));
      else notify.problem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };

  return {
    draft,
    setDraft,
    filled,
    setFilled,
    errors,
    failure,
    busy,
    submit,
    changed,
    markUnclear,
  };
}

function Fields({
  form: { draft, setDraft, filled, setFilled, errors, busy, markUnclear },
  wasSent,
}: {
  form: ReturnType<typeof useDraft>;
  /** True when it is stored as sent. */
  wasSent: boolean;
}) {
  const set = (change: Partial<ApplicationDraft>) => setDraft({ ...draft, ...change });
  const setStage = (stage: Stage) => {
    const next = withStage(draft, stage, { day: filled, wasSent });
    if (next.applied_on !== draft.applied_on) setFilled(next.applied_on);
    setDraft(next);
  };
  return (
    // Nothing can be typed while it is being saved, since the form closes after that.
    <fieldset disabled={busy} className="min-w-0 space-y-5">
      <div className="grid grid-cols-1 gap-5 sm:grid-cols-2">
        <TextField
          label={m.application.company}
          name="company"
          value={draft.company}
          error={errors.company}
          autoComplete="off"
          required
          onChange={(event) => set({ company: event.target.value })}
        />
        <TextField
          label={m.application.role}
          name="role"
          value={draft.role}
          error={errors.role}
          autoComplete="off"
          required
          onChange={(event) => set({ role: event.target.value })}
        />
        <SelectField
          label={m.application.stage}
          value={draft.stage}
          onChange={(event) => setStage(event.target.value as Stage)}
        >
          {ALL_STAGES.map((stage) => (
            <option key={stage} value={stage}>
              {m.stages[stage]}
            </option>
          ))}
        </SelectField>
        <DateField
          label={m.application.appliedOn}
          name="applied_on"
          value={draft.applied_on ?? ""}
          error={errors.applied_on}
          onUnclear={(isUnclear) => markUnclear("applied_on", isUnclear)}
          onChange={(applied_on) => {
            setFilled(null);
            set({ applied_on });
          }}
        />
      </div>
      <TextField
        label={m.application.url}
        name="url"
        type="url"
        inputMode="url"
        optional
        value={draft.url}
        error={errors.url}
        hint={m.application.urlHint}
        onChange={(event) => set({ url: event.target.value })}
      />
      <div className="grid grid-cols-1 gap-5 sm:grid-cols-[1fr_auto]">
        <TextField
          label={m.application.nextAction}
          name="next_action"
          optional
          value={draft.next_action}
          error={errors.next_action}
          placeholder={m.application.nextActionPlaceholder}
          onChange={(event) => set({ next_action: event.target.value })}
        />
        <DateField
          label={m.application.nextActionOn}
          name="next_action_on"
          value={draft.next_action_on ?? ""}
          error={errors.next_action_on}
          onUnclear={(isUnclear) => markUnclear("next_action_on", isUnclear)}
          onChange={(next_action_on) => set({ next_action_on })}
        />
      </div>
      <TextArea
        label={m.application.notes}
        optional
        value={draft.notes}
        placeholder={m.application.notesPlaceholder}
        onChange={(event) => set({ notes: event.target.value })}
      />
      <More draft={draft} set={set} />
    </fieldset>
  );
}

const WAYS = Object.keys(m.foundThrough) as FoundThrough[];

/** Details that pay off later. Closed until one of them says something the user should see. */
function More({
  draft,
  set,
}: {
  draft: ApplicationDraft;
  set: (change: Partial<ApplicationDraft>) => void;
}) {
  const cvs = useCvs();
  const [open] = useState(
    () => draft.found_through !== null || draft.worked_there_before || draft.cv_id !== null,
  );
  return (
    <details open={open} className="group border-t pt-4">
      <summary className="inline-flex min-h-9 items-center gap-1.5 text-sm font-medium text-accent underline-offset-4 hover:underline">
        <Icon name="down" className="size-4 transition-transform group-open:rotate-180" />
        {m.application.more}
      </summary>
      <div className="mt-4 space-y-5">
        <div className="grid grid-cols-1 gap-5 sm:grid-cols-2">
          <SelectField
            label={m.application.foundThrough}
            value={draft.found_through ?? ""}
            onChange={(event) =>
              set({ found_through: (event.target.value || null) as FoundThrough | null })
            }
          >
            <option value="">{m.application.notRecorded}</option>
            {WAYS.map((way) => (
              <option key={way} value={way}>
                {m.foundThrough[way]}
              </option>
            ))}
          </SelectField>
          <Loaded resource={cvs} rows={1}>
            {(all) =>
              all.length > 0 && (
                <SelectField
                  label={m.application.cvUsed}
                  value={draft.cv_id ?? ""}
                  onChange={(event) => set({ cv_id: Number(event.target.value) || null })}
                >
                  <option value="">{m.application.notRecorded}</option>
                  {all.map((cv) => (
                    <option key={cv.id} value={cv.id}>
                      {cv.name}
                    </option>
                  ))}
                </SelectField>
              )
            }
          </Loaded>
        </div>
        <Checkbox
          label={m.application.workedThere}
          checked={draft.worked_there_before}
          onChange={(worked_there_before) => set({ worked_there_before })}
        />
      </div>
    </details>
  );
}

export function AddApplication({
  start,
  onAdded,
  onClose,
}: {
  start: Partial<ApplicationDraft>;
  onAdded: ((added: Application) => void) | undefined;
  onClose: () => void;
}) {
  const notify = useNotify();
  const isShown = useShown();
  const formId = useId();
  const [first] = useState<ApplicationDraft>(() => ({ ...emptyDraft(), ...start }));
  const filledAtFirst = start.applied_on === undefined ? first.applied_on : null;
  const form = useDraft(first, filledAtFirst, async (draft, filled) => {
    const added = await api.addApplication(draft);
    rememberFilledDay(added.id, filled);
    showApplication(added);
    notify.say(m.application.created(added.company));
    onAdded?.(added);
    if (isShown.current) onClose();
    void applicationsChanged();
  });
  const { changed } = form;
  const unsaved = useUnsaved(changed, onClose);

  return (
    <Dialog
      side
      title={m.application.addTitle}
      onClose={unsaved.close}
      footer={
        <>
          <Button look="quiet" onClick={unsaved.close}>
            {m.common.cancel}
          </Button>
          <Button look="primary" type="submit" form={formId} busy={form.busy}>
            {m.application.create}
          </Button>
        </>
      }
    >
      <form id={formId} noValidate onSubmit={form.submit}>
        {form.failure && (
          <div className="mb-5">
            <Note tone="bad" alert>
              {form.failure}
            </Note>
          </div>
        )}
        <Fields form={form} wasSent={false} />
      </form>
      {unsaved.question}
    </Dialog>
  );
}

export function ApplicationPanel({ id, onClose }: { id: number; onClose: () => void }) {
  const applications = useApplications();
  const application = applications.data?.find((each) => each.id === id);
  // What was typed about an application stays when another window deletes it.
  const [typedAbout, setTypedAbout] = useState<Application>();
  const shown = application ?? typedAbout;
  if (shown) {
    return (
      <EditApplication
        application={shown}
        isGone={!application}
        onTyped={setTypedAbout}
        onClose={onClose}
      />
    );
  }
  return (
    <Dialog side title={m.application.title} onClose={onClose}>
      <Loaded resource={applications}>
        {() => <p className="text-muted-foreground">{m.application.missing}</p>}
      </Loaded>
    </Dialog>
  );
}

function EditApplication({
  application,
  isGone,
  onTyped,
  onClose,
}: {
  application: Application;
  isGone: boolean;
  /** Gets the application while the form has changes, and nothing when it has none. */
  onTyped: (about: Application | undefined) => void;
  onClose: () => void;
}) {
  const notify = useNotify();
  const isShown = useShown();
  const formId = useId();
  const [asking, setAsking] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string>();
  // What the form was filled from. The application itself can change while this is open.
  const [base, setBase] = useState(application);
  const [newer, setNewer] = useState<Application>();
  const first = draftOf(base);
  // A card opened while its own move is being saved gets its version a moment later.
  const isSame = Object.keys(differences(draftOf(application), first)).length === 0;
  const { updated_at } = isSame ? application : base;
  const form = useDraft(first, filledDay(base.id), async (draft, filled) => {
    try {
      showApplication(await api.updateApplication(base.id, { ...draft, updated_at }));
    } catch (error) {
      if (!isConflict(error) || !isShown.current) throw error;
      const now = (await api.applications()).find((each) => each.id === base.id);
      if (!now) throw error;
      setNewer(now);
      void applicationsChanged();
      return;
    }
    rememberFilledDay(base.id, filled);
    notify.say(m.application.saved);
    if (isShown.current) onClose();
    void applicationsChanged();
  });
  const mine = differences(tidy(form.draft), first);
  const cvs = useCvs().data ?? [];
  const continueFrom = (now: Application, kept: Partial<ApplicationDraft>) => {
    setBase(now);
    form.setDraft({ ...draftOf(now), ...kept });
    setNewer(undefined);
  };
  const { changed } = form;
  useEffect(() => onTyped(changed ? application : undefined), [changed, application, onTyped]);
  const unsaved = useUnsaved(changed, onClose);

  const remove = async () => {
    setDeleting(true);
    setDeleteError(undefined);
    try {
      await api.deleteApplication(base.id, updated_at);
      notify.say(m.application.deleted(application.company));
      if (isShown.current) onClose();
      forgetApplication(base.id);
      // Its history is gone too, so that is not asked for again.
      void invalidate("applications", "overview", "suggestions", "jobs");
    } catch (error) {
      if (!isShown.current) notify.problem(messageOf(error));
      if (isConflict(error)) {
        const all = await api.applications().catch(() => []);
        const now = all.find((each) => each.id === base.id);
        void applicationsChanged();
        if (now) {
          // It can only be deleted once the newer version was seen and chosen.
          setNewer(now);
          setAsking(false);
          setDeleting(false);
          return;
        }
      }
      setDeleteError(messageOf(error));
      setDeleting(false);
    }
  };

  return (
    <Dialog
      side
      title={application.role}
      subtitle={<p className="text-sm text-muted-foreground">{application.company}</p>}
      onClose={unsaved.close}
      footer={
        <>
          <Button
            look="quiet"
            icon="trash"
            className="mr-auto"
            disabled={isGone || newer !== undefined}
            onClick={() => setAsking(true)}
          >
            {m.application.delete}
          </Button>
          <Button
            look="primary"
            type="submit"
            form={formId}
            busy={form.busy}
            disabled={isGone || !changed || newer !== undefined}
          >
            {m.application.save}
          </Button>
        </>
      }
    >
      <div className="mb-6 flex flex-wrap gap-3 empty:hidden">
        <ExternalLink href={application.url} look="secondary" size="small">
          {m.application.openPosting}
        </ExternalLink>
        {application.job_id !== null && (
          <LinkButton
            size="small"
            icon="jobs"
            {...unsaved.link("jobs", { job: application.job_id })}
          >
            {m.application.viewJob}
          </LinkButton>
        )}
        {application.job_id !== null && (
          <LinkButton
            size="small"
            icon="cv"
            {...unsaved.link("cv", {
              job: application.job_id,
              name: m.common.at(application.role, application.company),
            })}
          >
            {m.application.checkCv}
          </LinkButton>
        )}
      </div>
      <form id={formId} noValidate onSubmit={form.submit}>
        {isGone && (
          <div className="mb-5">
            <Note tone="bad" alert>
              {m.application.goneWhileTyping}
            </Note>
          </div>
        )}
        {form.failure && (
          <div className="mb-5">
            <Note tone="bad" alert>
              {form.failure}
            </Note>
          </div>
        )}
        {newer && (
          <div className="mb-5">
            <Conflict
              title={m.application.conflictTitle}
              body={m.application.conflictBody}
              newer={changesIn(differences(draftOf(newer), first), mine, cvs)}
              onKeep={changed ? () => continueFrom(newer, mine) : null}
              onUseNewer={() => continueFrom(newer, {})}
            />
          </div>
        )}
        <Fields form={form} wasSent={isSent(base.stage)} />
      </form>
      {application.cv_id === null && application.cv_name && (
        <p className="mt-4 text-sm text-muted-foreground">
          {m.application.cvGone(application.cv_name)}
        </p>
      )}
      <div className="mt-8 border-t pt-6">
        <PeopleHere company={application.company} application={application} />
      </div>
      <History id={application.id} />
      {unsaved.question}
      {asking && (
        <ConfirmDialog
          title={m.application.deleteTitle}
          body={m.application.deleteBody(application.role, application.company)}
          confirm={m.application.deleteConfirm}
          busy={deleting}
          error={deleteError}
          onConfirm={() => void remove()}
          onCancel={() => setAsking(false)}
        />
      )}
    </Dialog>
  );
}

/** What changed elsewhere, in words. */
function changesIn(
  theirs: Partial<ApplicationDraft>,
  mine: Partial<ApplicationDraft>,
  cvs: CvInfo[],
): Newer[] {
  return (Object.keys(FIELD_LABELS) as (keyof typeof FIELD_LABELS)[])
    .filter((field) => field in theirs)
    .map((field) => ({
      label: FIELD_LABELS[field],
      value: shown(theirs, field, cvs),
      changedHere: field in mine,
    }));
}

/** Every field but the link to the job, so a new one cannot be left out of the question. */
const FIELD_LABELS: Record<Exclude<keyof ApplicationDraft, "job_id">, string> = {
  company: m.application.company,
  role: m.application.role,
  url: m.application.url,
  stage: m.application.stage,
  applied_on: m.application.appliedOn,
  next_action: m.application.nextAction,
  next_action_on: m.application.nextActionOn,
  notes: m.application.notes,
  found_through: m.application.conflictFound,
  worked_there_before: m.application.conflictWorked,
  cv_id: m.application.conflictCv,
};

function shown(
  draft: Partial<ApplicationDraft>,
  field: keyof typeof FIELD_LABELS,
  cvs: CvInfo[],
): string {
  const value = draft[field];
  if (field === "worked_there_before") return value ? m.common.yes : m.common.no;
  if (!value) return "";
  if (field === "found_through" && draft.found_through) return m.foundThrough[draft.found_through];
  if (field === "cv_id") return cvs.find((cv) => cv.id === value)?.name ?? "";
  if (field === "stage" && draft.stage) return m.stages[draft.stage];
  if (field === "applied_on" || field === "next_action_on") return formatDate(String(value));
  return String(value);
}

function History({ id }: { id: number }) {
  const history = useHistory(id);
  return (
    <section className="mt-8 border-t pt-6">
      <h3 className="mb-4 font-bold">{m.application.history}</h3>
      <Loaded resource={history} rows={1}>
        {(changes) => (
          <ol className="relative space-y-4 before:absolute before:top-2 before:bottom-2 before:left-[3.5px] before:w-px before:bg-border">
            {[...changes].reverse().map((change) => (
              <li key={`${change.at}${change.to}`} className="relative flex gap-4">
                <span className="mt-1.5 flex rounded-full bg-card">
                  <StageDot stage={change.to} />
                </span>
                <div className="min-w-0 text-sm">
                  <p>
                    {change.from === null
                      ? m.application.historyStart(m.stages[change.to])
                      : m.application.historyMove(m.stages[change.from], m.stages[change.to])}
                    {change.by_email && (
                      <span className="text-muted-foreground">, {m.application.byEmail}</span>
                    )}
                  </p>
                  <p className="label-mono mt-0.5">{formatMoment(change.at)}</p>
                </div>
              </li>
            ))}
          </ol>
        )}
      </Loaded>
    </section>
  );
}
