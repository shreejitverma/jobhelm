import { type DragEvent, type ReactNode, useId, useRef, useState } from "react";
import { api, type CvContent, isConflict, messageOf } from "../api/client.ts";
import { invalidate } from "../api/store.ts";
import type { CvInfo } from "../api/types.ts";
import { forget, forgetSaved, keptValue, useKept } from "../lib/kept.ts";
import { useShown } from "../lib/shown.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { TextArea } from "../ui/form.tsx";
import { Icon } from "../ui/icons.tsx";
import { Note } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";

const ACCEPTED = [".pdf", ".docx", ".md", ".txt"];

/** Gives a CV to JobHelm on this computer. Nothing leaves the machine. */
function useUpload(replaces: CvInfo | null, onAdded?: (cv: CvInfo) => void) {
  const notify = useNotify();
  const isShown = useShown();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const keep = async (content: CvContent) => {
    setBusy(true);
    setError(undefined);
    try {
      const cv = replaces ? await api.replaceCv(replaces, content) : await api.addCv(content);
      await invalidate("cvs", "cv", "review");
      if (isShown.current) onAdded?.(cv);
      notify.say(m.cv.uploaded(cv.name));
      return true;
    } catch (failure) {
      if (isShown.current) setError(messageOf(failure));
      else notify.problem(messageOf(failure));
      // Another window changed it. The page then shows that version, and its date.
      if (isConflict(failure)) void invalidate("cvs", "cv");
      return false;
    } finally {
      setBusy(false);
    }
  };
  const upload = async (file: File | undefined) => {
    if (!file) return;
    const name = file.name.toLowerCase();
    if (ACCEPTED.some((ending) => name.endsWith(ending))) await keep(file);
    else setError(m.cv.wrongType);
  };
  return { busy, error, upload, paste: keep };
}

function FileButton({
  label,
  look,
  busy,
  onFile,
  describedBy,
}: {
  label: string;
  look: "primary" | "secondary";
  busy: boolean;
  onFile: (file: File | undefined) => void;
  describedBy?: string;
}) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <>
      <input
        ref={input}
        type="file"
        accept={ACCEPTED.join(",")}
        aria-label={label}
        tabIndex={-1}
        className="hidden"
        onChange={(event) => {
          onFile(event.target.files?.[0]);
          // Lets the same file be chosen again after it was edited.
          event.target.value = "";
        }}
      />
      <Button
        look={look}
        icon="upload"
        busy={busy}
        aria-describedby={describedBy}
        onClick={() => input.current?.click()}
      >
        {busy ? m.cv.uploading : label}
      </Button>
    </>
  );
}

/** Under which name the text of a new CV is kept until it is added. */
const PASTED = "new cv";

function PasteForm({
  busy,
  paste,
  children,
}: {
  busy: boolean;
  paste: (text: string) => Promise<boolean>;
  children?: ReactNode;
}) {
  const [text, setText] = useKept(PASTED, "");
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        void paste(text).then((isKept) => {
          if (isKept) forgetSaved(PASTED, text);
        });
      }}
    >
      <fieldset disabled={busy} className="min-w-0">
        <TextArea
          label={m.cv.pasteCvLabel}
          rows={8}
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
      </fieldset>
      <div className="mt-3 flex flex-wrap gap-3">
        <Button type="submit" busy={busy} disabled={!text.trim()}>
          {m.cv.pasteCvButton}
        </Button>
        {children}
      </div>
    </form>
  );
}

/** Text that was pasted before a file was chosen instead. It stays in sight until it has a use. */
export function PastedCv() {
  const { busy, error, paste } = useUpload(null);
  const [text] = useKept(PASTED, "");
  const [wasThere] = useState(text !== "");
  if (!wasThere || text === "") return null;
  return (
    <Note tone="warn" title={m.cv.pastedLeft}>
      <div className="mt-3 text-foreground">
        <PasteForm busy={busy} paste={paste}>
          <Button disabled={busy} onClick={() => forget(PASTED)}>
            {m.cv.pastedDiscard}
          </Button>
        </PasteForm>
      </div>
      {error && (
        <p role="alert" className="mt-3 text-sm text-bad">
          {error}
        </p>
      )}
    </Note>
  );
}

export function UploadArea() {
  const { busy, error, upload, paste } = useUpload(null);
  const [pasting] = useState(keptValue(PASTED) !== undefined);
  const [over, setOver] = useState(false);
  const hintId = useId();
  const hover = (event: DragEvent) => {
    event.preventDefault();
    setOver(true);
  };
  return (
    <section
      aria-label={m.cv.uploadTitle}
      onDragEnter={hover}
      onDragOver={hover}
      onDragLeave={() => setOver(false)}
      onDrop={(event) => {
        event.preventDefault();
        setOver(false);
        void upload(event.dataTransfer.files[0]);
      }}
      className={`flex flex-col items-center rounded-card border border-dashed px-6 py-12 text-center transition-colors ${over ? "border-accent bg-accent/10" : "border-control/60"}`}
    >
      <span className="mb-4 flex size-11 items-center justify-center rounded-card border bg-card text-accent">
        <Icon name="cv" className="size-5" />
      </span>
      <p className="font-bold">{m.cv.uploadTitle}</p>
      <p id={hintId} className="mt-1.5 mb-5 max-w-sm text-sm leading-relaxed text-muted-foreground">
        {m.cv.uploadBody}
      </p>
      <FileButton
        label={m.cv.choose}
        look="primary"
        busy={busy}
        describedBy={hintId}
        onFile={(file) => void upload(file)}
      />
      <p className="mt-3 hidden text-sm text-muted-foreground sm:block">{m.cv.drop}</p>
      <details open={pasting} className="group mt-3 w-full max-w-md">
        <summary className="inline-flex min-h-9 items-center gap-1.5 text-sm font-medium text-accent underline-offset-4 hover:underline">
          <Icon name="down" className="size-4 transition-transform group-open:rotate-180" />
          {m.cv.pasteInstead}
        </summary>
        <div className="mt-3 text-left">
          <PasteForm busy={busy} paste={paste} />
        </div>
      </details>
      {error && (
        <p role="alert" className="mt-4 text-sm text-bad">
          {error}
        </p>
      )}
    </section>
  );
}

/** Adds another CV, or puts a new file in the place of one. */
export function CvFileButton({
  label,
  replaces,
  onAdded,
}: {
  label: string;
  replaces: CvInfo | null;
  /** Runs when a new CV is stored and this is still on the page. */
  onAdded?: (cv: CvInfo) => void;
}) {
  const { busy, error, upload } = useUpload(replaces, onAdded);
  return (
    <div>
      <FileButton label={label} look="secondary" busy={busy} onFile={(file) => void upload(file)} />
      {error && (
        <p role="alert" className="mt-2 text-sm text-bad">
          {error}
        </p>
      )}
    </div>
  );
}
