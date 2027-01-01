import { type DragEvent, useId, useRef, useState } from "react";
import { api, messageOf } from "../api/client.ts";
import { invalidate, setResource } from "../api/store.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { Icon } from "../ui/icons.tsx";
import { useNotify } from "../ui/toast.tsx";

const ACCEPTED = [".pdf", ".docx", ".md", ".txt"];

/** Sends a CV file to JobHelm on this computer. Nothing leaves the machine. */
function useUpload() {
  const notify = useNotify();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const upload = async (file: File | undefined) => {
    if (!file) return;
    const name = file.name.toLowerCase();
    if (!ACCEPTED.some((ending) => name.endsWith(ending))) {
      setError(m.cv.wrongType);
      return;
    }
    setBusy(true);
    setError(undefined);
    try {
      const cv = await api.uploadCv(file);
      setResource("cv", cv);
      await invalidate("review");
      notify.say(m.cv.uploaded(cv.file_name));
    } catch (failure) {
      setError(messageOf(failure));
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, upload };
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

export function UploadArea() {
  const { busy, error, upload } = useUpload();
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
      {error && (
        <p role="alert" className="mt-4 text-sm text-bad">
          {error}
        </p>
      )}
    </section>
  );
}

export function ReplaceCv() {
  const { busy, error, upload } = useUpload();
  return (
    <div>
      <FileButton
        label={m.cv.replace}
        look="secondary"
        busy={busy}
        onFile={(file) => void upload(file)}
      />
      {error && (
        <p role="alert" className="mt-2 text-sm text-bad">
          {error}
        </p>
      )}
    </div>
  );
}
