import { type FormEvent, useId, useState } from "react";
import { api, isConflict, messageOf } from "../api/client.ts";
import { invalidate } from "../api/store.ts";
import type { Application, Job, Person, PersonDraft } from "../api/types.ts";
import { daysFromToday, formatDate, today } from "../lib/format.ts";
import { useLatest } from "../lib/latest.ts";
import { m } from "../messages.ts";
import { Button, IconButton } from "../ui/button.tsx";
import { ConfirmDialog, Dialog } from "../ui/dialog.tsx";
import { SelectField, TextArea, TextField } from "../ui/form.tsx";
import { Facts, Loaded, Note } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { usePeople, usePeopleAt, useTracker } from "./data.ts";

const EMPTY: PersonDraft = {
  name: "",
  company: "",
  role: "",
  known_from: "",
  contact: "",
  notes: "",
};

export const peopleChanged = () => invalidate("people", "overview");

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
  const here = at.data ?? [];
  const others = (everyone.data ?? []).filter(
    (person) => linked(person) && !here.some((each) => each.id === person.id),
  );
  const known = [...here, ...others];

  return (
    <section aria-label={m.people.here}>
      <h3 className="font-bold">{m.people.here}</h3>
      {known.length === 0 ? (
        <p className="mt-1 text-sm text-muted-foreground">{m.people.hereHint}</p>
      ) : (
        <ul aria-label={m.people.here} className="mt-3 divide-y rounded-card border">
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
            people={(everyone.data ?? []).filter(
              (person) => !known.some((each) => each.id === person.id),
            )}
          />
        )}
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
  if (people.length === 0) return null;
  return (
    <SelectField
      label={m.people.linkOther}
      className="w-56"
      value=""
      onChange={async (event) => {
        try {
          await api.linkPerson(application.id, Number(event.target.value));
          await peopleChanged();
        } catch (error) {
          notify.problem(messageOf(error));
        }
      }}
    >
      <option value="">{m.people.linkChoose}</option>
      {people.map((person) => (
        <option key={person.id} value={person.id}>
          {person.company ? m.people.nameAt(person.name, person.company) : person.name}
        </option>
      ))}
    </SelectField>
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
  const [changing, setChanging] = useState(false);
  const link = person.links.find((each) => each.application_id === application?.id);
  const asked = link?.asked_on ?? null;
  const [day, setDay] = useState(asked ?? today());

  const setAsked = async (day: string | null) => {
    setBusy(true);
    try {
      // Asking is about one job, so that job has to be in the pipeline.
      const id = application?.id ?? (job ? await tracker.track(job, "saved") : undefined);
      if (id === undefined) return;
      await api.setAsked(id, person.id, { asked_on: day });
      await peopleChanged();
      setChanging(false);
      notify.say(day ? m.people.askedToast(person.name) : m.common.saved);
    } catch (error) {
      notify.problem(messageOf(error));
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
                setChanging(true);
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
              if (day) void setAsked(day);
            }}
          >
            <TextField
              label={m.people.askedDate}
              type="date"
              max={today()}
              value={day}
              onChange={(event) => setDay(event.target.value)}
            />
            <Button size="small" type="submit" busy={busy} disabled={!day || day > today()}>
              {m.common.save}
            </Button>
            <Button size="small" look="quiet" busy={busy} onClick={() => void setAsked(null)}>
              {m.people.notAsked}
            </Button>
          </form>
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
  const formId = useId();
  const [saved, setSaved] = useState(person);
  const [first, setFirst] = useState<PersonDraft>(() =>
    person ? draftOf(person) : { ...EMPTY, ...start },
  );
  const [draft, setDraft] = useState(first);
  const latest = useLatest(draft);
  const [based, setBased] = useState(person?.updated_at ?? "");
  const [nameError, setNameError] = useState<string>();
  const [failure, setFailure] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState<"leave" | "delete" | null>(null);
  const changed = JSON.stringify(draft) !== JSON.stringify(first);
  const set = (change: Partial<PersonDraft>) => setDraft({ ...draft, ...change });

  /** Makes the next try start from the newest version. If that fails, the next try says so. */
  const rebase = async (id: number) => {
    const all = await api.people().catch(() => []);
    const now = all.find((each) => each.id === id);
    if (now) setBased(now.updated_at);
    void peopleChanged();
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
      const stored = saved
        ? await api.updatePerson(saved.id, { ...draft, based_on: based })
        : await api.addPerson(draft);
      notify.say(m.people.saved(stored.name));
      if (!saved) await onAdded?.(stored);
      void peopleChanged();
      if (latest.current === draft) {
        onClose();
        return;
      }
      // Something was typed in the meantime. It is a change to what is stored now.
      setSaved(stored);
      setFirst(draftOf(stored));
      setBased(stored.updated_at);
    } catch (error) {
      setFailure(messageOf(error));
      // Changed in another window: saving again is then the user's own choice.
      if (saved && isConflict(error)) await rebase(saved.id);
    }
    setBusy(false);
  };

  const remove = async () => {
    if (!saved) return;
    setBusy(true);
    try {
      await api.deletePerson(saved.id, based);
      notify.say(m.people.removed(saved.name));
      onClose();
      void peopleChanged();
    } catch (error) {
      setAsking(null);
      setFailure(messageOf(error));
      setBusy(false);
      if (isConflict(error)) await rebase(saved.id);
    }
  };

  return (
    <Dialog
      side
      title={saved ? saved.name : m.people.addTitle}
      onClose={() => (changed ? setAsking("leave") : onClose())}
      footer={
        <>
          {saved && (
            <Button
              look="quiet"
              icon="trash"
              className="mr-auto"
              onClick={() => setAsking("delete")}
            >
              {m.common.remove}
            </Button>
          )}
          <Button look="primary" type="submit" form={formId} busy={busy} disabled={!changed}>
            {m.common.save}
          </Button>
        </>
      }
    >
      <form id={formId} noValidate onSubmit={save} className="space-y-5">
        {failure && (
          <Note tone="bad" alert>
            {failure}
          </Note>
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
        <div className="grid gap-5 sm:grid-cols-2">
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
      </form>
      {asking === "leave" && (
        <ConfirmDialog
          title={m.application.discardTitle}
          body={m.people.discardBody}
          confirm={m.application.discard}
          cancel={m.application.keepEditing}
          onConfirm={onClose}
          onCancel={() => setAsking(null)}
        />
      )}
      {asking === "delete" && saved && (
        <ConfirmDialog
          title={m.people.removeTitle(saved.name)}
          body={m.people.removeBody}
          confirm={m.common.remove}
          busy={busy}
          onConfirm={() => void remove()}
          onCancel={() => setAsking(null)}
        />
      )}
    </Dialog>
  );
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
            {all.length > 8 && (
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
