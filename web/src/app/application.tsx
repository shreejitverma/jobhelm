import { type FormEvent, useId, useState } from "react";
import { api, messageOf } from "../api/client.ts";
import { invalidate } from "../api/store.ts";
import type { Application, ApplicationDraft, FoundThrough, Stage } from "../api/types.ts";
import { formatMoment } from "../lib/format.ts";
import { href } from "../lib/router.ts";
import { ALL_STAGES, draftOf, emptyDraft, withStage } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { Button, ExternalLink, LinkButton } from "../ui/button.tsx";
import { ConfirmDialog, Dialog } from "../ui/dialog.tsx";
import { Checkbox, SelectField, TextArea, TextField } from "../ui/form.tsx";
import { Loaded, Note, StageDot } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { applicationsChanged, useApplications, useCvs, useHistory } from "./data.ts";
import { PeopleHere } from "./people.tsx";

type Errors = { company?: string; role?: string; url?: string };

function check(draft: ApplicationDraft): Errors {
  const errors: Errors = {};
  if (!draft.company.trim()) errors.company = m.application.companyRequired;
  if (!draft.role.trim()) errors.role = m.application.roleRequired;
  if (draft.url.trim() && !/^https?:\/\/\S+$/i.test(draft.url.trim())) {
    errors.url = m.application.urlInvalid;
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
    // A date with nothing to do would show up as an empty reminder.
    next_action_on: draft.next_action.trim() ? draft.next_action_on : null,
  };
}

/** The form's state: the draft, its problems, and how to send it. */
function useDraft(start: ApplicationDraft, send: (draft: ApplicationDraft) => Promise<void>) {
  const [draft, setDraft] = useState(start);
  const [errors, setErrors] = useState<Errors>({});
  const [failure, setFailure] = useState<string>();
  const [busy, setBusy] = useState(false);

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const found = check(draft);
    setErrors(found);
    const first = (["company", "role", "url"] as const).find((name) => found[name]);
    if (first) {
      event.currentTarget.querySelector<HTMLElement>(`[name="${first}"]`)?.focus();
      return;
    }
    setBusy(true);
    setFailure(undefined);
    try {
      await send(tidy(draft));
    } catch (error) {
      setFailure(messageOf(error));
      setBusy(false);
    }
  };

  return { draft, setDraft, errors, failure, busy, submit };
}

function Fields({
  draft,
  setDraft,
  errors,
}: {
  draft: ApplicationDraft;
  setDraft: (draft: ApplicationDraft) => void;
  errors: Errors;
}) {
  const set = (change: Partial<ApplicationDraft>) => setDraft({ ...draft, ...change });
  return (
    <div className="space-y-5">
      <div className="grid gap-5 sm:grid-cols-2">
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
          onChange={(event) => setDraft(withStage(draft, event.target.value as Stage))}
        >
          {ALL_STAGES.map((stage) => (
            <option key={stage} value={stage}>
              {m.stages[stage]}
            </option>
          ))}
        </SelectField>
        <TextField
          label={m.application.appliedOn}
          type="date"
          value={draft.applied_on ?? ""}
          onChange={(event) => set({ applied_on: event.target.value || null })}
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
      <div className="grid gap-5 sm:grid-cols-[1fr_auto]">
        <TextField
          label={m.application.nextAction}
          optional
          value={draft.next_action}
          placeholder={m.application.nextActionPlaceholder}
          onChange={(event) => set({ next_action: event.target.value })}
        />
        <TextField
          label={m.application.nextActionOn}
          type="date"
          value={draft.next_action_on ?? ""}
          onChange={(event) => set({ next_action_on: event.target.value || null })}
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
    </div>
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
  const cvs = useCvs().data ?? [];
  const [open] = useState(
    () => draft.found_through !== null || draft.worked_there_before || draft.cv_id !== null,
  );
  return (
    <details open={open} className="border-t pt-4">
      <summary className="inline-flex min-h-9 items-center text-sm font-medium text-accent underline-offset-4 hover:underline">
        {m.application.more}
      </summary>
      <div className="mt-4 space-y-5">
        <div className="grid gap-5 sm:grid-cols-2">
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
          {cvs.length > 0 && (
            <SelectField
              label={m.application.cvUsed}
              value={draft.cv_id ?? ""}
              onChange={(event) => set({ cv_id: Number(event.target.value) || null })}
            >
              <option value="">{m.application.notRecorded}</option>
              {cvs.map((cv) => (
                <option key={cv.id} value={cv.id}>
                  {cv.name}
                </option>
              ))}
            </SelectField>
          )}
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
  const formId = useId();
  const [first] = useState<ApplicationDraft>(() => ({ ...emptyDraft(), ...start }));
  const [leaving, setLeaving] = useState(false);
  const form = useDraft(first, async (draft) => {
    const added = await api.addApplication(draft);
    await applicationsChanged();
    notify.say(m.application.created(added.company));
    onAdded?.(added);
    onClose();
  });
  const changed = JSON.stringify(form.draft) !== JSON.stringify(first);

  return (
    <Dialog
      side
      title={m.application.addTitle}
      onClose={() => (changed ? setLeaving(true) : onClose())}
      footer={
        <>
          <Button look="quiet" onClick={onClose}>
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
        <Fields {...form} />
      </form>
      {leaving && <DiscardDialog onDiscard={onClose} onStay={() => setLeaving(false)} />}
    </Dialog>
  );
}

function DiscardDialog({ onDiscard, onStay }: { onDiscard: () => void; onStay: () => void }) {
  return (
    <ConfirmDialog
      title={m.application.discardTitle}
      body={m.application.discardBody}
      confirm={m.application.discard}
      cancel={m.application.keepEditing}
      onConfirm={onDiscard}
      onCancel={onStay}
    />
  );
}

export function ApplicationPanel({ id, onClose }: { id: number; onClose: () => void }) {
  const applications = useApplications();
  const application = applications.data?.find((each) => each.id === id);
  if (application) return <EditApplication application={application} onClose={onClose} />;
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
  onClose,
}: {
  application: Application;
  onClose: () => void;
}) {
  const notify = useNotify();
  const formId = useId();
  const [asking, setAsking] = useState<"leave" | "delete" | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string>();
  const [first] = useState(() => draftOf(application));
  const form = useDraft(first, async (draft) => {
    await api.updateApplication(application.id, draft);
    await applicationsChanged();
    notify.say(m.application.saved);
    onClose();
  });
  const changed = JSON.stringify(form.draft) !== JSON.stringify(first);

  const remove = async () => {
    setDeleting(true);
    setDeleteError(undefined);
    try {
      await api.deleteApplication(application.id);
      notify.say(m.application.deleted(application.company));
      onClose();
      // Its history is gone too, so that is not asked for again.
      await invalidate("applications", "overview", "jobs");
    } catch (error) {
      setDeleteError(messageOf(error));
      setDeleting(false);
    }
  };

  return (
    <Dialog
      side
      title={application.role}
      subtitle={<p className="text-sm text-muted-foreground">{application.company}</p>}
      onClose={() => (changed ? setAsking("leave") : onClose())}
      footer={
        <>
          <Button look="quiet" icon="trash" className="mr-auto" onClick={() => setAsking("delete")}>
            {m.application.delete}
          </Button>
          <Button look="primary" type="submit" form={formId} busy={form.busy} disabled={!changed}>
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
            href={href("jobs", { job: application.job_id })}
            onClick={onClose}
          >
            {m.application.viewJob}
          </LinkButton>
        )}
        {application.job_id !== null && (
          <LinkButton
            size="small"
            icon="cv"
            href={href("cv", {
              job: application.job_id,
              name: m.common.at(application.role, application.company),
            })}
            onClick={onClose}
          >
            {m.application.checkCv}
          </LinkButton>
        )}
      </div>
      <form id={formId} noValidate onSubmit={form.submit}>
        {form.failure && (
          <div className="mb-5">
            <Note tone="bad" alert>
              {form.failure}
            </Note>
          </div>
        )}
        <Fields {...form} />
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
      {asking === "leave" && <DiscardDialog onDiscard={onClose} onStay={() => setAsking(null)} />}
      {asking === "delete" && (
        <ConfirmDialog
          title={m.application.deleteTitle}
          body={m.application.deleteBody(application.role, application.company)}
          confirm={m.application.deleteConfirm}
          busy={deleting}
          error={deleteError}
          onConfirm={() => void remove()}
          onCancel={() => setAsking(null)}
        />
      )}
    </Dialog>
  );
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
