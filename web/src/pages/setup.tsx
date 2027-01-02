import { type ReactNode, useEffect, useRef, useState } from "react";
import { FindEmployers } from "../app/boards.tsx";
import { useBoards, useCvs, useMail } from "../app/data.ts";
import { LOOKING, LookingForFields } from "../app/looking-for.tsx";
import { ConnectMail } from "../app/mail.tsx";
import { UploadArea } from "../app/upload.tsx";
import { forget, useKept } from "../lib/kept.ts";
import { ANYTHING, setPreference, usePreferences } from "../lib/preferences.ts";
import { navigate } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { Icon, Logo } from "../ui/icons.tsx";
import { useNotify } from "../ui/toast.tsx";

const STEPS = ["looking", "boards", "cv", "mail"] as const;

/** Four short steps for the first visit. Each one saves as it goes, so leaving loses nothing. */
export function SetupPage() {
  const notify = useNotify();
  const boards = useBoards();
  const cvs = useCvs();
  const mail = useMail();
  const { lookingFor } = usePreferences();
  const [looking, setLooking] = useKept(LOOKING, lookingFor ?? ANYTHING);
  const [index, setIndex] = useState(0);
  const heading = useRef<HTMLHeadingElement>(null);
  const firstStep = useRef(true);
  const step = STEPS[index] ?? "looking";
  const last = index === STEPS.length - 1;
  const watching = boards.data?.length ?? 0;

  // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the step changes
  useEffect(() => {
    if (firstStep.current) {
      firstStep.current = false;
      return;
    }
    window.scrollTo(0, 0);
    heading.current?.focus({ preventScroll: true });
  }, [index]);

  const keepLooking = () => {
    // Words that were cleared are gone too, or Today would still filter by them.
    setPreference("lookingFor", filled.looking ? looking : null);
    forget(LOOKING);
  };
  const finish = () => {
    keepLooking();
    setPreference("setupDone", true);
    navigate("today", {}, true);
    // Each board was read when it was added, so there is nothing to start.
    if (watching === 0) notify.say(m.setup.doneNoBoards);
  };
  const forward = () => (last ? finish() : setIndex(index + 1));

  const filled: Record<(typeof STEPS)[number], boolean> = {
    looking:
      looking.text.trim() !== "" ||
      looking.place.trim() !== "" ||
      looking.levels.length + looking.workplaces.length > 0,
    boards: watching > 0,
    cv: (cvs.data?.length ?? 0) > 0,
    mail: (mail.data?.accounts.length ?? 0) > 0,
  };

  const texts: Record<(typeof STEPS)[number], { title: string; body: string }> = {
    looking: { title: m.setup.lookingTitle, body: m.setup.lookingBody },
    boards: { title: m.setup.boardsTitle, body: m.setup.boardsBody },
    cv: { title: m.setup.cvTitle, body: m.setup.cvBody },
    mail: { title: m.setup.mailTitle, body: m.setup.mailBody },
  };

  const content: Record<(typeof STEPS)[number], ReactNode> = {
    looking: <LookingForFields value={looking} onChange={setLooking} />,
    boards: <FindEmployers />,
    cv: cvs.data?.[0] ? <Done text={m.cv.uploaded(cvs.data[0].name)} /> : <UploadArea />,
    mail: mail.data?.accounts[0] ? (
      <Done text={m.mail.connected(mail.data.accounts[0].address)} />
    ) : (
      <ConnectMail />
    ),
  };

  return (
    <div className="mx-auto flex min-h-dvh max-w-2xl flex-col px-4 py-8 sm:px-8 sm:py-12">
      <header className="mb-10">
        <div className="mb-8 flex items-center justify-between gap-4">
          <span className="flex items-center gap-2.5 font-mono text-lg font-bold tracking-tighter">
            <Logo />
            <span>
              <span className="text-accent">Job</span>
              <span className="text-muted-foreground">Helm</span>
            </span>
          </span>
          <Button look="quiet" size="small" onClick={finish}>
            {m.setup.skipAll}
          </Button>
        </div>
        {index > 0 && <h1 className="sr-only">{m.setup.title}</h1>}
        {index === 0 && (
          <div className="mb-8">
            <h1 className="text-3xl font-bold tracking-tight sm:text-4xl">{m.setup.title}</h1>
            <p className="mt-2 text-muted-foreground">{m.setup.intro}</p>
            <p className="mt-4 flex items-center gap-2 text-sm">
              <Icon name="lock" className="size-4 text-accent" />
              {m.setup.private}
            </p>
          </div>
        )}
        <p className="label-mono">{m.setup.step(index + 1, STEPS.length)}</p>
        <div aria-hidden="true" className="mt-3 grid grid-cols-4 gap-2">
          {STEPS.map((name, at) => (
            <span
              key={name}
              className={`h-1 rounded-full ${at <= index ? "bg-accent" : "bg-border"}`}
            />
          ))}
        </div>
      </header>
      <main className="flex-1">
        <h2 ref={heading} tabIndex={-1} className="text-xl font-bold tracking-tight outline-none">
          {texts[step].title}
        </h2>
        <p className="mt-1.5 mb-7 text-muted-foreground">{texts[step].body}</p>
        {content[step]}
      </main>
      <footer className="sticky bottom-0 mt-10 flex flex-wrap items-center gap-3 border-t bg-background py-4">
        {index > 0 && (
          <Button look="quiet" icon="back" onClick={() => setIndex(index - 1)}>
            {m.setup.back}
          </Button>
        )}
        <span className="label-mono ml-auto max-sm:hidden" role="status">
          {step === "boards" && watching > 0 && m.setup.boardsPicked(watching)}
        </span>
        <Button
          className="max-sm:ml-auto"
          look={filled[step] ? "primary" : "secondary"}
          onClick={() => {
            keepLooking();
            forward();
          }}
        >
          {filled[step] ? (last ? m.setup.finish : m.setup.next) : m.setup.skipStep}
        </Button>
      </footer>
    </div>
  );
}

function Done({ text }: { text: string }) {
  return (
    <p className="flex items-center gap-3 rounded-card border bg-card p-5">
      <Icon name="check" className="size-5 text-good" />
      {text}
    </p>
  );
}
