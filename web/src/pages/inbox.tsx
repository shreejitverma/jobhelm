import { useEffect, useId, useRef, useState } from "react";
import { ApiError, api, messageOf } from "../api/client.ts";
import { invalidate, setResource } from "../api/store.ts";
import type { Application, MailStatus, Stage, Suggestion } from "../api/types.ts";
import {
  applicationsChanged,
  mailCheck,
  useApplications,
  useMail,
  useSuggestions,
} from "../app/data.ts";
import { describe, saysNothingNew, senderOf } from "../app/inbox-text.ts";
import { usePanels } from "../app/panels.tsx";
import { formatAgo, formatList, formatMoment, formatRelativeDay } from "../lib/format.ts";
import { href, useRoute } from "../lib/router.ts";
import { useShown } from "../lib/shown.ts";
import { ALL_STAGES, isClosed, movesForward, SIGNAL_STAGES } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { Button, LinkButton } from "../ui/button.tsx";
import { SelectField } from "../ui/form.tsx";
import { Icon, type IconName } from "../ui/icons.tsx";
import { EmptyState, Loaded, Note, PageHeader, PlainText, Skeleton, Tag } from "../ui/layout.tsx";
import { useRowFocus } from "../ui/rows.ts";
import { useNotify } from "../ui/toast.tsx";

export function InboxPage() {
  const suggestions = useSuggestions();
  const applications = useApplications();
  const mail = useMail();
  const connected = (mail.data?.accounts.length ?? 0) > 0;
  const both = {
    data:
      suggestions.data && applications.data
        ? { suggestions: suggestions.data, applications: applications.data }
        : undefined,
    error: suggestions.error ?? applications.error,
    loading: suggestions.loading || applications.loading,
    reload: () => {
      suggestions.reload();
      applications.reload();
    },
  };
  // The page then asks for a check itself, so the button is not shown twice.
  const check = mail.data ? mailCheck(mail.data) : undefined;
  const asksForCheck = connected && check?.state !== "read" && both.data?.suggestions.length === 0;

  return (
    <>
      <PageHeader
        title={m.pages.inbox}
        intro={m.inbox.intro}
        actions={
          connected &&
          mail.data && (
            <>
              <span className="label-mono">
                {mail.data.last_sync
                  ? m.inbox.lastSync(formatAgo(mail.data.last_sync))
                  : m.inbox.neverSynced}
              </span>
              {!asksForCheck && <CheckMail />}
            </>
          )
        }
      />
      <div className="max-w-3xl space-y-5">
        {mail.error !== undefined && mail.data === undefined && (
          <Loaded resource={mail}>{() => null}</Loaded>
        )}
        {mail.data && mail.data.failures.length > 0 && <MailFailures mail={mail.data} />}
        <Loaded resource={both}>
          {(data) => {
            if (data.suggestions.length > 0) {
              return (
                <div className="space-y-5">
                  <Note icon="lock" title={m.inbox.promise}>
                    {m.inbox.promiseBody}
                  </Note>
                  <Suggestions all={data.suggestions} applications={data.applications} />
                </div>
              );
            }
            if (!mail.data || !check) return mail.error === undefined ? <Skeleton /> : null;
            if (!connected) {
              return (
                <EmptyState icon="mail" title={m.inbox.noAccountTitle} body={m.inbox.noAccountBody}>
                  <LinkButton look="primary" href={href("settings", { section: "mail" })}>
                    {m.inbox.connect}
                  </LinkButton>
                </EmptyState>
              );
            }
            const due = checkDue(mail.data);
            return due ? (
              <EmptyState icon={due.icon} title={due.title} body={due.body}>
                <CheckMail look="primary" />
              </EmptyState>
            ) : (
              <EmptyState icon="check" title={m.inbox.emptyTitle} body={m.inbox.emptyBody} />
            );
          }}
        </Loaded>
      </div>
    </>
  );
}

function Suggestions({ all, applications }: { all: Suggestion[]; applications: Application[] }) {
  const list = useRowFocus();
  return (
    <ul ref={list} aria-label={m.pages.inbox} className="space-y-5">
      {all.map((suggestion) => (
        <SuggestionCard key={suggestion.id} suggestion={suggestion} applications={applications} />
      ))}
    </ul>
  );
}

/** Why nobody can say that there is no new email, or null when a check was made lately. */
function checkDue(mail: MailStatus): { icon: IconName; title: string; body: string } | null {
  const check = mailCheck(mail);
  switch (check.state) {
    case "failed":
      return { icon: "warning", title: m.inbox.failedTitle, body: m.inbox.failedBody };
    case "unchecked": {
      const unread = mail.accounts.filter((each) => each.last_sync === null);
      const addresses = formatList(unread.map((each) => each.address));
      return {
        icon: "mail",
        title: m.inbox.uncheckedTitle,
        body: m.inbox.uncheckedBody(addresses),
      };
    }
    case "old":
      return {
        icon: "mail",
        title: m.inbox.oldTitle(formatRelativeDay(check.since)),
        body: m.inbox.oldBody,
      };
    default:
      return null;
  }
}

/** The same on another page, as a short note. */
export function MailCheckNote({ mail }: { mail: MailStatus }) {
  const due = checkDue(mail);
  if (!due) return null;
  return (
    <Note
      tone={due.icon === "warning" ? "warn" : "info"}
      icon={due.icon}
      title={due.title}
      action={<CheckMail />}
    >
      {due.body}
    </Note>
  );
}

/** Reads the mailboxes now and reports what was found, including anything that failed. */
export function useMailSync() {
  const notify = useNotify();
  const [busy, setBusy] = useState(false);
  const sync = async () => {
    setBusy(true);
    try {
      const status = await api.syncMail();
      setResource("mail", status);
      // A suggestion can be about an application that this page does not know yet.
      await invalidate("applications", "overview");
      const waiting = await api.suggestions();
      setResource("suggestions", waiting);
      if (status.failures.length > 0) notify.problem(m.inbox.checkedWithFailures);
      else notify.say(m.inbox.checked(waiting.length));
    } catch (error) {
      notify.problem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };
  return { busy, sync };
}

function CheckMail({ look = "secondary" }: { look?: "primary" | "secondary" }) {
  const { busy, sync } = useMailSync();
  return (
    <Button look={look} icon="refresh" busy={busy} onClick={() => void sync()}>
      {busy ? m.inbox.checking : m.inbox.check}
    </Button>
  );
}

export function MailFailures({ mail, link = true }: { mail: MailStatus; link?: boolean }) {
  return (
    <Note
      tone="warn"
      title={m.inbox.failureTitle}
      action={
        link && (
          <LinkButton size="small" href={href("settings", { section: "mail" })}>
            {m.inbox.fixInSettings}
          </LinkButton>
        )
      }
    >
      <ul>
        {mail.failures.map((failure) => (
          <li key={`${failure.address}${failure.folder}`}>
            {failure.address}
            {failure.folder && `, ${m.mail.folder(failure.folder)}`}: {failure.error}
          </li>
        ))}
      </ul>
    </Note>
  );
}

type Mode = "offer" | "change" | "dismiss";

export function SuggestionCard({
  suggestion,
  applications,
}: {
  suggestion: Suggestion;
  applications: Application[];
}) {
  const notify = useNotify();
  const { openApplication, addApplication } = usePanels();
  const { params } = useRoute();
  const card = useRef<HTMLLIElement>(null);
  const titleId = useId();
  const { reply } = suggestion;

  const matched = applications.find((each) => each.id === suggestion.application_id);
  const proposed = suggestion.proposed_stage;
  const moves = matched !== undefined && proposed !== null && proposed !== matched.stage;
  const isUnclear = matched !== undefined && !moves && !saysNothingNew(suggestion, matched);

  const [mode, setMode] = useState<Mode>("offer");
  // The button that opened a choice comes back when the choice is left, and so does the focus.
  const [left, setLeft] = useState<Mode>();
  const leave = () => {
    setLeft(mode);
    setMode("offer");
  };
  const [chosenId, setChosenId] = useState<number | null>(matched?.id ?? null);
  const [chosenStage, setChosenStage] = useState<Stage | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [choiceError, setChoiceError] = useState<string>();
  const isShown = useShown();

  const chosen = applications.find((each) => each.id === chosenId);
  const from = chosen?.stage ?? "saved";
  const stages = ALL_STAGES.filter((to) => to === from || movesForward(from, to));
  // The server proposes a stage only for an application it found, so the email's own is used here.
  const suggested = SIGNAL_STAGES[reply.signal];
  const stage = [chosenStage, suggested].find((to) => to && stages.includes(to)) ?? from;

  // A link from Today points at one email.
  const asked = params.get("email") === String(suggestion.id);
  useEffect(() => {
    if (!asked) return;
    card.current?.scrollIntoView({ block: "center" });
    card.current?.focus({ preventScroll: true });
  }, [asked]);

  const send = async (run: () => Promise<void>, done: () => void) => {
    setBusy(true);
    setError(undefined);
    try {
      await run();
      done();
      await invalidate("suggestions", "overview");
    } catch (failure) {
      if (isShown.current) setError(messageOf(failure));
      else notify.problem(messageOf(failure));
      setBusy(false);
      // Something changed since this page loaded, so show how things are now.
      if (failure instanceof ApiError && [404, 409].includes(failure.status)) {
        void invalidate("suggestions", "applications", "overview");
      }
    }
  };

  const approve = (application: Application, to: Stage) =>
    send(
      () =>
        api.decide(suggestion.id, {
          action: "approve",
          application_id: application.id,
          stage: to,
        }),
      () => {
        const text = to === application.stage ? m.inbox.approvedSame : m.inbox.approved;
        notify.say(text(application.company, m.stages[to]), {
          label: m.inbox.viewApplication,
          leavesForm: true,
          run: () => openApplication(application.id),
        });
        void applicationsChanged();
      },
    );

  const dismiss = () =>
    send(
      () => api.decide(suggestion.id, { action: "dismiss" }),
      () => notify.say(m.inbox.dismissed),
    );

  const change = describe(suggestion, matched);

  return (
    <li ref={card} tabIndex={-1} aria-labelledby={titleId} className="rounded-card border bg-card">
      <div className="p-5 sm:p-6">
        <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
          <Tag tone="accent">{m.signals[reply.signal]}</Tag>
          <time dateTime={reply.received_at} className="label-mono">
            {formatMoment(reply.received_at)}
          </time>
        </div>
        <h2 id={titleId} className="mt-3 font-bold">
          {reply.subject}
        </h2>
        <p className="mt-0.5 text-sm text-muted-foreground">
          <span className="sr-only">{m.inbox.from} </span>
          {senderOf(suggestion)}
          {reply.from_name && (
            <>
              {" "}
              <span className="inline-block max-w-full">({reply.from_address})</span>
            </>
          )}
        </p>
        {reply.snippet && (
          <PlainText
            text={reply.snippet}
            className="mt-4 border-l-2 pl-4 text-sm text-muted-foreground"
          />
        )}
      </div>
      <div className="border-t px-5 py-4 sm:px-6">
        <p className="label-mono mb-1.5">{m.inbox.suggestion}</p>
        <p className="flex items-start gap-2 font-medium wrap-anywhere">
          {moves && <Icon name="move" className="mt-1 size-4 text-accent" />}
          {change}
        </p>
        {error && (
          <p role="alert" className="mt-3 text-sm text-bad">
            {error}
          </p>
        )}

        {mode === "offer" && (
          <div className="mt-4 flex flex-wrap gap-3">
            {moves && (
              <Button
                look="primary"
                icon="check"
                busy={busy}
                aria-label={m.inbox.approveLabel(change)}
                onClick={() => void approve(matched, proposed)}
              >
                {m.inbox.approve}
              </Button>
            )}
            {isUnclear && (
              <Button
                look="primary"
                disabled={busy}
                aria-label={m.inbox.openLabel(matched.company)}
                onClick={() => openApplication(matched.id)}
              >
                {m.inbox.openApplication}
              </Button>
            )}
            {matched && !moves && !isUnclear && (
              // The application is already there, so nothing is lost and there is no question to ask.
              <Button
                look="primary"
                icon="check"
                busy={busy}
                aria-label={m.inbox.gotItLabel(reply.subject)}
                onClick={() => void dismiss()}
              >
                {m.inbox.gotIt}
              </Button>
            )}
            <Button
              look={matched ? "secondary" : "primary"}
              autoFocus={left === "change"}
              disabled={busy}
              aria-label={
                matched ? m.inbox.changeLabel(reply.subject) : m.inbox.chooseLabel(reply.subject)
              }
              onClick={() => setMode("change")}
            >
              {matched ? m.inbox.change : m.inbox.choose}
            </Button>
            {(moves || isUnclear || !matched) && (
              <Button
                look="quiet"
                autoFocus={left === "dismiss"}
                disabled={busy}
                aria-label={m.inbox.dismissLabel(reply.subject)}
                onClick={() => setMode("dismiss")}
              >
                {m.inbox.dismiss}
              </Button>
            )}
          </div>
        )}

        {mode === "change" && (
          <form
            className="mt-4"
            onSubmit={(event) => {
              event.preventDefault();
              if (chosen) void approve(chosen, stage);
              else setChoiceError(m.inbox.applicationRequired);
            }}
          >
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <SelectField
                label={m.inbox.applicationField}
                value={chosenId ?? ""}
                error={choiceError}
                // Moves the keyboard to the first choice after pressing Change.
                autoFocus
                onChange={(event) => {
                  setChosenId(Number(event.target.value) || null);
                  setChosenStage(null);
                  setChoiceError(undefined);
                }}
              >
                <option value="">{m.inbox.applicationPrompt}</option>
                {[...applications]
                  .sort(
                    (a, b) =>
                      Number(isClosed(a.stage)) - Number(isClosed(b.stage)) ||
                      a.company.localeCompare(b.company),
                  )
                  .map((each) => (
                    <option key={each.id} value={each.id}>
                      {each.company}: {each.role}
                    </option>
                  ))}
              </SelectField>
              <SelectField
                label={m.inbox.stageField}
                hint={m.inbox.forwardOnly}
                disabled={!chosen}
                value={stage}
                onChange={(event) => setChosenStage(event.target.value as Stage)}
              >
                {stages.map((each) => (
                  <option key={each} value={each}>
                    {each === chosen?.stage ? m.inbox.keepAt(m.stages[each]) : m.stages[each]}
                  </option>
                ))}
              </SelectField>
            </div>
            <div className="mt-4 flex flex-wrap gap-3">
              <Button look="primary" type="submit" busy={busy}>
                {m.inbox.applyChange}
              </Button>
              <Button look="quiet" disabled={busy} onClick={leave}>
                {m.common.cancel}
              </Button>
              {!matched && (
                <Button
                  look="quiet"
                  icon="plus"
                  disabled={busy}
                  onClick={() =>
                    addApplication({ company: reply.from_name }, (added) => {
                      setChosenId(added.id);
                      setChoiceError(undefined);
                    })
                  }
                >
                  {m.inbox.addNew}
                </Button>
              )}
            </div>
          </form>
        )}

        {mode === "dismiss" && (
          <div className="mt-4">
            <p className="text-sm text-muted-foreground">{m.inbox.dismissConfirm}</p>
            <div className="mt-3 flex flex-wrap gap-3">
              <Button
                look="danger"
                busy={busy}
                // The button that asked is gone, so the keyboard moves here.
                autoFocus
                onClick={() => void dismiss()}
              >
                {m.inbox.dismissYes}
              </Button>
              <Button disabled={busy} onClick={leave}>
                {m.inbox.dismissNo}
              </Button>
            </div>
          </div>
        )}
      </div>
    </li>
  );
}
