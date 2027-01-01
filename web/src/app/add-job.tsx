import { type FormEvent, useId, useState } from "react";
import { ApiError, api, isConflict, messageOf } from "../api/client.ts";
import { invalidate } from "../api/store.ts";
import { href, navigate } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { ConfirmDialog, Dialog, useUnsaved } from "../ui/dialog.tsx";
import { TextArea, TextField } from "../ui/form.tsx";
import { Note } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";

const NEEDS_TEXT = 422;

/** The first line of a posting is nearly always its title. */
function titleIn(text: string): string {
  const first = text
    .split("\n")
    .map((line) => line.trim())
    .find(Boolean);
  return first && first.length <= 100 ? first : "";
}

/**
 * Keeps a job from anywhere. A link is enough when it is on a board JobHelm can read. Otherwise it
 * says why, and asks for the text. That is how people who search on LinkedIn or Indeed use it.
 */
export function AddJob({ onClose }: { onClose: () => void }) {
  const notify = useNotify();
  const formId = useId();
  const [url, setUrl] = useState("");
  const [text, setText] = useState("");
  const [title, setTitle] = useState<string>();
  const [company, setCompany] = useState("");
  const [location, setLocation] = useState("");
  const [withText, setWithText] = useState(false);
  const [reason, setReason] = useState<string>();
  const [failure, setFailure] = useState<string>();
  /** Asked before the text of a job that the user applied to is replaced. */
  const [question, setQuestion] = useState<string>();
  const [busy, setBusy] = useState(false);
  // The title follows the text until the user types one.
  const shownTitle = title ?? titleIn(text);
  const typed = [url, text, title ?? "", company, location].some((each) => each.trim());
  const unsaved = useUnsaved(typed, onClose);

  const save = async (event: FormEvent | null, replace = false) => {
    event?.preventDefault();
    setFailure(undefined);
    if (!withText && !url.trim()) {
      setFailure(m.addJob.needsSomething);
      return;
    }
    if (withText && !(text.trim() && shownTitle.trim() && company.trim())) {
      setFailure(m.addJob.needsAll);
      return;
    }
    setBusy(true);
    try {
      const added = await api.addJob(
        withText ? { url, text, title: shownTitle, company, location, replace } : { url },
      );
      void invalidate("jobs");
      const { job, can_follow: board } = added;
      const message = added.is_new ? m.addJob.added(job.title) : m.addJob.known(job.title);
      if (board) {
        notify.say(m.addJob.addedFollow(message, job.company), {
          label: m.addJob.follow,
          run: async () => {
            try {
              const followed = await api.addBoard({ url: board, company: job.company });
              await invalidate("boards", "jobs");
              if (followed.error) notify.problem(followed.error);
              else notify.say(m.boards.added(followed.company));
            } catch (error) {
              notify.problem(messageOf(error));
            }
          },
        });
      } else {
        notify.say(message);
      }
      onClose();
      navigate("jobs", { job: job.id });
    } catch (error) {
      if (error instanceof ApiError && error.status === NEEDS_TEXT) {
        setReason(error.message);
        setWithText(true);
      } else if (isConflict(error) && !replace) {
        setQuestion(messageOf(error));
      } else {
        setFailure(messageOf(error));
      }
      setBusy(false);
    }
  };

  return (
    <Dialog
      side
      title={m.addJob.title}
      onClose={unsaved.close}
      footer={
        <Button look="primary" type="submit" form={formId} busy={busy}>
          {busy ? m.addJob.adding : m.addJob.add}
        </Button>
      }
    >
      <form id={formId} noValidate onSubmit={save}>
        <fieldset disabled={busy} className="min-w-0 space-y-5">
          <p className="text-sm text-muted-foreground">{m.addJob.intro}</p>
          {failure && (
            <Note tone="bad" alert>
              {failure}
            </Note>
          )}
          <TextField
            label={m.addJob.url}
            type="url"
            inputMode="url"
            optional={withText}
            placeholder="https://"
            value={url}
            onChange={(event) => setUrl(event.target.value)}
          />
          {reason && (
            <div role="status">
              <Note tone="info">{reason}</Note>
            </div>
          )}
          {withText ? (
            <>
              <TextArea
                label={m.addJob.text}
                rows={10}
                value={text}
                hint={m.addJob.textHint}
                onChange={(event) => setText(event.target.value)}
              />
              <TextField
                label={m.addJob.jobTitle}
                value={shownTitle}
                autoComplete="off"
                onChange={(event) => setTitle(event.target.value)}
              />
              <div className="grid grid-cols-1 gap-5 sm:grid-cols-2">
                <TextField
                  label={m.addJob.company}
                  value={company}
                  autoComplete="off"
                  onChange={(event) => setCompany(event.target.value)}
                />
                <TextField
                  label={m.addJob.location}
                  optional
                  value={location}
                  autoComplete="off"
                  onChange={(event) => setLocation(event.target.value)}
                />
              </div>
            </>
          ) : (
            <Button look="quiet" size="small" onClick={() => setWithText(true)}>
              {m.addJob.noLink}
            </Button>
          )}
        </fieldset>
      </form>
      {unsaved.question}
      {question && (
        <ConfirmDialog
          title={m.addJob.replaceTitle}
          body={question}
          confirm={m.addJob.replace}
          cancel={m.addJob.keepOld}
          onConfirm={() => {
            setQuestion(undefined);
            void save(null, true);
          }}
          onCancel={() => setQuestion(undefined)}
        />
      )}
    </Dialog>
  );
}

export const addJobAddress = href("jobs", { add: true });
