import { type FormEvent, useId, useState } from "react";
import { api, isConflict, messageOf } from "../api/client.ts";
import { invalidate } from "../api/store.ts";
import type { Application, Job, Person, PersonDraft } from "../api/types.ts";
import { daysFromToday, formatDate, today } from "../lib/format.ts";
import { forget, forgetSaved, useKept } from "../lib/kept.ts";
import { useShown } from "../lib/shown.ts";
import { m } from "../messages.ts";
import { Button, IconButton } from "../ui/button.tsx";
import { ConfirmDialog, Dialog, useUnsaved } from "../ui/dialog.tsx";
import { DateField, dateProblem, SelectField, TextArea, TextField } from "../ui/form.tsx";
import { Facts, Loaded, Note } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { Conflict, differences, type Newer } from "./conflict.tsx";
import { usePeople, usePeopleAt, useTracker } from "./data.ts";

const EMPTY: PersonDraft = {
  name: "",
  company: "",
  role: "",
  known_from: "",
  contact: "",
  notes: "",
};

export const peopleChanged = () => invalidate("people", "overview", "applications");

/**
 * Who could help with a job. It stays one short line until there is someone to show.
 * JobHelm only remembers; it never contacts anyone.
 */
export function PeopleHere({
  company,
  application,
  job,
}: {
  company: string;
  /** The application, or null when the job is not tracked yet. */
  application: Application | null;
  job?: Job;
}) {
  const notify = useNotify();
  const at = usePeopleAt(company);
  const everyone = usePeople();
  const [editing, setEditing] = useState<Person | "new" | null>(null);
  const link = async (person: number) => {
    if (!application) return;
    try {
      await api.linkPerson(application.id, person);
    } catch (error) {
      notify.problem(messageOf(error));
    }
  };
  const linked = (person: Person) =>
    person.links.some((link) => link.application_id === application?.id);
  // Without a company there is nobody to look for there.
  const here = company.trim() ? at.data : [];
  const both = {
    data: here && everyone.data ? { here, everyone: everyone.data } : undefined,
    error: at.error ?? everyone.error,
    loading: at.loading || everyone.loading,
    reload: () => {
      at.reload();
      everyone.reload();
    },
  };

  return (
    <section aria-label={m.people.here}>
      <h3 className="font-bold">{m.people.here}</h3>
      <div className="mt-3">
        <Loaded resource={both} rows={1}>
          {(people) => {
            const others = people.everyone.filter(
              (person) => linked(person) && !people.here.some((each) => each.id === person.id),
            );
            const known = [...people.here, ...others];
            return (
              <>
                {known.length === 0 ? (
                  <p className="-mt-2 text-sm text-muted-foreground">{m.people.hereHint}</p>
                ) : (
                  <ul aria-label={m.people.here} className="divide-y rounded-card border">
                    {known.map((person) => (
                      <PersonHere
                        key={person.id}
                        person={person}
                        application={application}
                        {...(job ? { job } : {})}
                        onEdit={() => setEditing(person)}
                      />
                    ))}
                  </ul>
                )}
                <div className="mt-3 flex flex-wrap items-end gap-3">
                  <Button size="small" icon="plus" onClick={() => setEditing("new")}>
                    {known.length === 0 ? m.people.addHere : m.people.addAnother}
                  </Button>
                  {application && (
                    <LinkSomeone
                      application={application}
                      people={people.everyone.filter(
                        (person) => !known.some((each) => each.id === person.id),
                      )}
                    />
                  )}
                </div>
              </>
            );
          }}
        </Loaded>
      </div>
      {editing !== null && (
        <PersonDialog
          person={editing === "new" ? null : editing}
          start={{ company }}
          onAdded={async (person) => {
            if (application) await link(person.id);
          }}
          onClose={() => setEditing(null)}
        />
      )}
    </section>
  );
}

/** For someone who can help although they work elsewhere, such as a former colleague. */
function LinkSomeone({ application, people }: { application: Application; people: Person[] }) {
  const notify = useNotify();
  const [chosen, setChosen] = useState("");
  const [busy, setBusy] = useState(false);
  if (people.length === 0) return null;
  const link = async () => {
    setBusy(true);
    try {
      await api.linkPerson(application.id, Number(chosen));
      await peopleChanged();
      setChosen("");
    } catch (error) {
      notify.problem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <SelectField
        label={m.people.linkOther}
        className="w-56"
        value={chosen}
        onChange={(event) => setChosen(event.target.value)}
      >
        <option value="">{m.people.linkChoose}</option>
        {people.map((person) => (
          <option key={person.id} value={person.id}>
            {person.company ? m.people.nameAt(person.name, person.company) : person.name}
          </option>
        ))}
      </SelectField>
      <Button size="small" busy={busy} disabled={!chosen} onClick={() => void link()}>
        {m.people.link}
      </Button>
    </>
  );
}

function PersonHere({
  person,
  application,
  job,
  onEdit,
}: {
  person: Person;
  application: Application | null;
  job?: Job;
  onEdit: () => void;
}) {
  const notify = useNotify();
  const tracker = useTracker();
  const [busy, setBusy] = useState(false);
  const link = person.links.find((each) => each.application_id === application?.id);
  const asked = link?.asked_on ?? null;
  // Null while it is not being changed. A day that was typed stays when this is left.
  const keptAs = `asked ${application?.id} ${person.id}`;
  const [day, setDay] = useKept<string | null>(keptAs, null, (now) => now !== asked);
  const changing = day !== null;
  const [dayError, setDayError] = useState<string>();

  const setAsked = async (next: string | null) => {
    const sent = day;
    setBusy(true);
    try {
      // Asking is about one job, so that job has to be in the pipeline.
      const id = application?.id ?? (job ? await tracker.track(job, "saved") : undefined);
      if (id === undefined) return;
      const { links } = await api.setAsked(id, person.id, { asked_on: next });
      const reminder = links.find((each) => each.application_id === id)?.reminder_on;
      await peopleChanged();
      forgetSaved(keptAs, sent);
      if (!next) notify.say(m.common.saved);
      else if (reminder) notify.say(m.people.askedToast(person.name, formatDate(reminder)));
      else notify.say(m.people.askedNoReminder(person.name));
    } catch (error) {
      notify.problem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };

  const unlink = async () => {
    if (!application) return;
    setBusy(true);
    try {
      await api.unlinkPerson(application.id, person);
      forget(keptAs);
      await peopleChanged();
      notify.say(m.people.unlinked(person.name), {
        label: m.common.undo,
        run: async () => {
          try {
            if (asked) {
              await api.setAsked(application.id, person.id, { asked_on: asked });
              // A reminder that was done with stays so.
              if (!link?.reminder_on) await api.finishFollowUp(application.id, person.id);
            } else {
              await api.linkPerson(application.id, person.id);
            }
            await peopleChanged();
          } catch (error) {
            notify.problem(messageOf(error));
          }
        },
      });
    } catch (error) {
      notify.problem(messageOf(error));
      if (isConflict(error)) void peopleChanged();
    } finally {
      setBusy(false);
    }
  };

  return (
    <li className="flex flex-wrap items-start gap-x-4 gap-y-2 px-4 py-3">
      <div className="min-w-0 flex-1 basis-48">
        <p className="font-semibold">{person.name}</p>
        <Facts items={[person.role, person.known_from]} />
        {person.contact && <p className="mt-0.5 text-sm break-words">{person.contact}</p>}
        {asked && !changing && (
          <p className="label-mono mt-1.5">
            {m.people.askedOn(formatDate(asked))}{" "}
            <button
              type="button"
              className="text-accent underline underline-offset-4"
              onClick={() => {
                setDay(asked);
              }}
            >
              {m.people.changeDate}
            </button>
          </p>
        )}
        {changing && (
          // Typing a year gives a full date after every figure, so it is saved with a button.
          <form
            noValidate
            className="mt-2 flex flex-wrap items-end gap-3"
            onSubmit={(event) => {
              event.preventDefault();
              const field = event.currentTarget.elements.namedItem("asked_on");
              if (!(field instanceof HTMLInputElement)) return;
              const problem =
                dateProblem(field) ??
                (day ? (day > today() ? m.dates.future : undefined) : m.dates.unclear);
              setDayError(problem);
              if (problem) field.focus();
              else if (day) void setAsked(day);
            }}
          >
            <fieldset disabled={busy} className="min-w-0">
              <DateField
                label={m.people.askedDate}
                name="asked_on"
                max={today()}
                value={day}
                error={dayError}
                onChange={(next) => setDay(next ?? "")}
              />
            </fieldset>
            <Button size="small" type="submit" busy={busy}>
              {m.common.save}
            </Button>
            <Button size="small" look="quiet" busy={busy} onClick={() => void setAsked(null)}>
              {m.people.notAsked}
            </Button>
          </form>
        )}
        {link && (
          <Button
            size="small"
            look="quiet"
            className="mt-1 -ml-2.5"
            busy={busy}
            aria-label={m.people.unlinkLabel(person.name)}
            onClick={() => void unlink()}
          >
            {m.people.unlink}
          </Button>
        )}
      </div>
      <div className="flex items-center gap-1">
        {!asked && (
          <Button
            size="small"
            busy={busy}
            aria-label={m.people.askedLabel(person.name)}
            onClick={() => void setAsked(today())}
          >
            {m.people.asked}
          </Button>
        )}
        <IconButton icon="edit" label={m.people.edit(person.name)} onClick={onEdit} />
      </div>
    </li>
  );
}

/** Adds a person, or changes one. What was typed stays when saving fails. */
export function PersonDialog({
  person,
  start = {},
  onAdded,
  onClose,
}: {
  person: Person | null;
  start?: Partial<PersonDraft>;
  /** Runs after a new person is stored. It reports its own problems. */
  onAdded?: (person: Person) => Promise<void>;
  onClose: () => void;
}) {
  const notify = useNotify();
  const isShown = useShown();
  const formId = useId();
  // Typed text stays when the page behind this is left with Back. With it stays the version it was
  // made from, so that it still cannot replace a newer one unseen.
  const keptAs = `person ${person?.id ?? `new at ${start.company ?? ""}`}`;
  const empty = { ...EMPTY, ...start };
  const [form, setForm] = useKept<{ base: Person | null; draft: PersonDraft }>(
    keptAs,
    { base: person, draft: person ? draftOf(person) : empty },
    (form) => !isSame(form.draft, form.base ? draftOf(form.base) : empty),
  );
  const { base, draft } = form;
  const first = base ? draftOf(base) : empty;
  const [newer, setNewer] = useState<Person>();
  const [nameError, setNameError] = useState<string>();
  const [failure, setFailure] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState(false);
  const changed = !isSame(draft, first);
  const close = () => {
    forget(keptAs);
    onClose();
  };
  const unsaved = useUnsaved(changed, close);
  const set = (change: Partial<PersonDraft>) =>
    setForm((now) => ({ ...now, draft: { ...now.draft, ...change } }));
  const mine = differences(draft, first);

  /** Shows the version from the other window. Nothing is saved before the user has chosen. */
  const showNewer = async (id: number): Promise<boolean> => {
    const all = await api.people().catch(() => []);
    const now = all.find((each) => each.id === id);
    void peopleChanged();
    setNewer(now);
    return now !== undefined;
  };
  const continueFrom = (now: Person, kept: Partial<PersonDraft>) => {
    setForm({ base: now, draft: { ...draftOf(now), ...kept } });
    setNewer(undefined);
  };

  const save = async (event: FormEvent) => {
    event.preventDefault();
    if (!draft.name.trim()) {
      setNameError(m.people.nameRequired);
      return;
    }
    setBusy(true);
    setFailure(undefined);
    try {
      const stored = base
        ? await api.updatePerson(base.id, { ...draft, based_on: base.updated_at })
        : await api.addPerson(draft);
      notify.say(m.people.saved(stored.name));
      if (!base) await onAdded?.(stored);
      forgetSaved(keptAs, form);
      if (isShown.current) onClose();
      void peopleChanged();
    } catch (error) {
      if (!isShown.current) notify.problem(messageOf(error));
      const shown = base && isConflict(error) && (await showNewer(base.id));
      if (!shown) setFailure(messageOf(error));
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!base) return;
    setBusy(true);
    setFailure(undefined);
    try {
      await api.deletePerson(base.id, base.updated_at);
      notify.say(m.people.removed(base.name));
      forget(keptAs);
      if (isShown.current) onClose();
      void peopleChanged();
    } catch (error) {
      if (!isShown.current) notify.problem(messageOf(error));
      setAsking(false);
      const shown = isConflict(error) && (await showNewer(base.id));
      if (!shown) setFailure(messageOf(error));
      setBusy(false);
    }
  };

  return (
    <Dialog
      side
      title={person ? person.name : m.people.addTitle}
      onClose={unsaved.close}
      footer={
        <>
          {person && (
            <Button
              look="quiet"
              icon="trash"
              className="mr-auto"
              disabled={newer !== undefined}
              onClick={() => setAsking(true)}
            >
              {m.common.remove}
            </Button>
          )}
          <Button
            look="primary"
            type="submit"
            form={formId}
            busy={busy}
            disabled={!changed || newer !== undefined}
          >
            {m.common.save}
          </Button>
        </>
      }
    >
      <form id={formId} noValidate onSubmit={save}>
        <fieldset disabled={busy} className="min-w-0 space-y-5">
          {failure && (
            <Note tone="bad" alert>
              {failure}
            </Note>
          )}
          {newer && (
            <Conflict
              title={m.people.conflictTitle}
              body={m.people.conflictBody}
              newer={changesIn(differences(draftOf(newer), first), mine)}
              onKeep={changed ? () => continueFrom(newer, mine) : null}
              onUseNewer={() => continueFrom(newer, {})}
            />
          )}
          <p className="text-sm text-muted-foreground">{m.people.private}</p>
          <TextField
            label={m.people.name}
            value={draft.name}
            error={nameError}
            autoComplete="off"
            required
            onChange={(event) => set({ name: event.target.value })}
          />
          <div className="grid grid-cols-1 gap-5 sm:grid-cols-2">
            <TextField
              label={m.people.company}
              optional
              value={draft.company}
              autoComplete="off"
              onChange={(event) => set({ company: event.target.value })}
            />
            <TextField
              label={m.people.role}
              optional
              value={draft.role}
              autoComplete="off"
              onChange={(event) => set({ role: event.target.value })}
            />
          </div>
          <TextField
            label={m.people.knownFrom}
            optional
            value={draft.known_from}
            placeholder={m.people.knownFromPlaceholder}
            autoComplete="off"
            onChange={(event) => set({ known_from: event.target.value })}
          />
          <TextField
            label={m.people.contact}
            optional
            value={draft.contact}
            placeholder={m.people.contactPlaceholder}
            autoComplete="off"
            onChange={(event) => set({ contact: event.target.value })}
          />
          <TextArea
            label={m.people.notes}
            optional
            value={draft.notes}
            onChange={(event) => set({ notes: event.target.value })}
          />
        </fieldset>
      </form>
      {unsaved.question}
      {asking && person && (
        <ConfirmDialog
          title={m.people.removeTitle(person.name)}
          body={m.people.removeBody}
          confirm={m.common.remove}
          busy={busy}
          onConfirm={() => void remove()}
          onCancel={() => setAsking(false)}
        />
      )}
    </Dialog>
  );
}

const isSame = (a: PersonDraft, b: PersonDraft) => Object.keys(differences(a, b)).length === 0;

const FIELD_LABELS: Record<keyof PersonDraft, string> = {
  name: m.people.name,
  company: m.people.company,
  role: m.people.role,
  known_from: m.people.knownFrom,
  contact: m.people.contact,
  notes: m.people.notes,
};

/** What changed elsewhere, in words. */
function changesIn(theirs: Partial<PersonDraft>, mine: Partial<PersonDraft>): Newer[] {
  return (Object.keys(theirs) as (keyof PersonDraft)[]).map((field) => ({
    label: FIELD_LABELS[field],
    value: theirs[field] ?? "",
    changedHere: field in mine,
  }));
}

function draftOf(person: Person): PersonDraft {
  const { name, company, role, known_from, contact, notes } = person;
  return { name, company, role, known_from, contact, notes };
}

/** Everyone, for the People page. */
export function PeopleList({ onOpen }: { onOpen: (person: Person) => void }) {
  const people = usePeople();
  const [word, setWord] = useState("");
  return (
    <Loaded resource={people} rows={3}>
      {(all) => {
        const wanted = word.trim().toLocaleLowerCase();
        const shown = all.filter((person) =>
          `${person.name} ${person.company} ${person.role} ${person.known_from}`
            .toLocaleLowerCase()
            .includes(wanted),
        );
        return (
          <div className="max-w-3xl">
            {(all.length > 8 || word !== "") && (
              <TextField
                label={m.people.search}
                type="search"
                className="mb-5 max-w-sm"
                value={word}
                onChange={(event) => setWord(event.target.value)}
              />
            )}
            {shown.length === 0 && <p className="text-muted-foreground">{m.people.noMatch}</p>}
            {shown.length > 0 && (
              <ul aria-label={m.pages.people} className="divide-y rounded-card border bg-card">
                {shown.map((person) => (
                  <li key={person.id} className="px-4 py-4 sm:px-5">
                    <button
                      type="button"
                      onClick={() => onOpen(person)}
                      className="text-left font-semibold underline-offset-4 hover:text-accent hover:underline"
                    >
                      {person.name}
                    </button>
                    <Facts items={[person.company, person.role, person.known_from]} />
                    {person.links.some((link) => isRecent(link.asked_on)) && (
                      <p className="label-mono mt-1.5">{m.people.askedRecently}</p>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </div>
        );
      }}
    </Loaded>
  );
}

const isRecent = (day: string | null) => day !== null && daysFromToday(day) >= -30;
