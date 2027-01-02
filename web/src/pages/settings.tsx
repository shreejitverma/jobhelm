import { type FormEvent, type ReactNode, useState } from "react";
import { api, messageOf } from "../api/client.ts";
import { setResource } from "../api/store.ts";
import type { AiStatus, AiUpdate, SuggestedModel } from "../api/types.ts";
import { AcceptedWords } from "../app/accepted-words.tsx";
import { Reconnect, RestoreBackup, SaveBackup } from "../app/backup.tsx";
import { FindEmployers, WatchedBoards } from "../app/boards.tsx";
import { useAi, useAiModels } from "../app/data.ts";
import { ImportLinks } from "../app/imports.tsx";
import { Licenses } from "../app/licenses.tsx";
import { LOOKING, LookingForFields } from "../app/looking-for.tsx";
import { ConnectMail, MailAccounts } from "../app/mail.tsx";
import { QuitButton } from "../app/quit.tsx";
import { RefreshButton } from "../app/refresh.tsx";
import { today } from "../lib/format.ts";
import { forget, keep, keptValue, useKept } from "../lib/kept.ts";
import { ANYTHING, setPreference, type Theme, usePreferences } from "../lib/preferences.ts";
import { href, navigate, useRoute } from "../lib/router.ts";
import { saveFile } from "../lib/save-file.ts";
import { useShown } from "../lib/shown.ts";
import { m } from "../messages.ts";
import { Button, LinkButton } from "../ui/button.tsx";
import { clearIfSent, RadioChips, TextField } from "../ui/form.tsx";
import { Card, LeftBehind, Loaded, Note, PageHeader } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";

type SectionName = keyof typeof m.settings.sections;
const SECTIONS = Object.keys(m.settings.sections) as SectionName[];
const CONTENT: Record<SectionName, () => ReactNode> = {
  looking: Looking,
  boards: Boards,
  mail: Mail,
  ai: Ai,
  look: Look,
  data: Data,
};

export function SettingsPage() {
  const { params } = useRoute();
  const section = SECTIONS.find((name) => name === params.get("section")) ?? "looking";
  const Content = CONTENT[section];
  return (
    <>
      <PageHeader title={m.pages.settings} intro={m.settings.intro} />
      <div className="grid grid-cols-1 items-start gap-8 nav:grid-cols-[12rem_minmax(0,1fr)] nav:gap-12">
        <nav aria-label={m.settings.nav}>
          <ul className="flex flex-wrap gap-2 nav:flex-col nav:gap-1">
            {SECTIONS.map((name) => (
              <li key={name}>
                <a
                  href={href("settings", { section: name, again: params.get("again") })}
                  aria-current={name === section ? "true" : undefined}
                  className="flex min-h-11 items-center rounded-card border px-3 text-sm font-medium text-muted-foreground transition-colors hover:text-foreground aria-[current=true]:border-accent/50 aria-[current=true]:bg-accent/10 aria-[current=true]:text-accent nav:min-h-10 nav:border-transparent nav:aria-[current=true]:border-transparent"
                >
                  {m.settings.sections[name]}
                </a>
              </li>
            ))}
          </ul>
          <div className="mt-3 nav:mt-6 nav:border-t nav:pt-4">
            <QuitButton />
          </div>
        </nav>
        <section aria-label={m.settings.sections[section]} className="max-w-3xl min-w-0 space-y-6">
          <Reconnect again={params.get("again")} />
          <Content />
        </section>
      </div>
    </>
  );
}

function Heading({ name, hint }: { name: SectionName; hint?: string }) {
  return (
    <div>
      <h2 className="text-xl font-bold tracking-tight">{m.settings.sections[name]}</h2>
      {hint && <p className="mt-1 text-sm text-muted-foreground">{hint}</p>}
    </div>
  );
}

function Block({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <Card>
      <h3 className="font-bold">{title}</h3>
      {hint && <p className="mt-1 text-sm text-muted-foreground">{hint}</p>}
      <div className="mt-5">{children}</div>
    </Card>
  );
}

function Looking() {
  const { lookingFor } = usePreferences();
  const notify = useNotify();
  const [value, setValue] = useKept(LOOKING, lookingFor ?? ANYTHING);
  return (
    <>
      <Heading name="looking" hint={m.looking.hint} />
      <Card>
        <form
          onSubmit={(event) => {
            event.preventDefault();
            setPreference("lookingFor", value);
            forget(LOOKING);
            notify.say(m.looking.saved);
          }}
        >
          <LookingForFields value={value} onChange={setValue} />
          <Button look="primary" type="submit" className="mt-6">
            {m.common.save}
          </Button>
        </form>
      </Card>
    </>
  );
}

function Boards() {
  return (
    <>
      <div className="flex flex-wrap items-end justify-between gap-4">
        <Heading name="boards" hint={m.boards.hint} />
        <RefreshButton />
      </div>
      <div>
        <h3 className="mb-3 font-bold">{m.boards.watching}</h3>
        <WatchedBoards />
      </div>
      <Block title={m.boards.followTitle}>
        <FindEmployers />
      </Block>
    </>
  );
}

function Mail() {
  return (
    <>
      <Heading name="mail" hint={m.mail.hint} />
      <div>
        <h3 className="mb-3 font-bold">{m.mail.accounts}</h3>
        <MailAccounts />
      </div>
      <Block title={m.mail.addTitle}>
        <ConnectMail />
      </Block>
    </>
  );
}

const THEMES: { value: Theme; label: string }[] = [
  { value: "dark", label: m.look.dark },
  { value: "light", label: m.look.light },
  { value: "system", label: m.look.system },
];

function Look() {
  const { theme } = usePreferences();
  return (
    <>
      <Heading name="look" />
      <Card>
        <RadioChips
          label={m.look.theme}
          options={THEMES}
          value={theme}
          onChange={(next) => setPreference("theme", next)}
        />
      </Card>
    </>
  );
}

function Ai() {
  const ai = useAi();
  return (
    <>
      <Heading name="ai" hint={m.ai.hint} />
      <Loaded resource={ai} rows={2}>
        {(status) => <AiForm status={status} />}
      </Loaded>
    </>
  );
}

type AiChoice = "off" | "anthropic" | "open_ai_compatible";
const AI_CHOICES: { value: AiChoice; label: string }[] = [
  { value: "off", label: m.ai.off },
  { value: "anthropic", label: m.ai.anthropic },
  { value: "open_ai_compatible", label: m.ai.compatible },
];
const AI_HINTS: Record<AiChoice, string> = {
  off: m.ai.offHint,
  anthropic: m.ai.anthropicHint,
  open_ai_compatible: m.ai.compatibleHint,
};
const DEFAULT_MODEL = "claude-opus-5-6";

type AiProblems = { model?: string; base_url?: string; key?: string; request?: string };

type AiFields = { choice: AiChoice; model: string; baseUrl: string; key: string };

/** The server drops a slash at the end, so an address with one is the same address. */
function sameAddress(typed: string, saved: string): boolean {
  return typed.trim().replace(/\/+$/, "") === saved;
}

function AiForm({ status }: { status: AiStatus }) {
  const notify = useNotify();
  const [form, setForm] = useKept<AiFields>("ai settings", {
    choice: status.provider ?? "off",
    model: status.model ?? "",
    baseUrl: status.base_url ?? "",
    key: "",
  });
  const { choice, model, baseUrl, key } = form;
  const set = (change: Partial<AiFields>) => setForm((now) => ({ ...now, ...change }));
  const [problems, setProblems] = useState<AiProblems>({});
  const [warning, setWarning] = useState<string>();
  const [busy, setBusy] = useState(false);
  const isShown = useShown();

  // The server drops a saved key when the service or its address changes.
  const keySaved =
    status.has_key &&
    status.provider === choice &&
    (choice === "anthropic" || sameAddress(baseUrl, status.base_url ?? ""));

  const choose = (next: AiChoice) => {
    setProblems({});
    // The fields mean something different for each service, so old values do not carry over.
    const saved = status.provider === next;
    setForm({
      choice: next,
      model: saved ? (status.model ?? "") : next === "anthropic" ? DEFAULT_MODEL : "",
      baseUrl: saved ? (status.base_url ?? "") : "",
      key: "",
    });
  };

  const save = async (event: FormEvent) => {
    event.preventDefault();
    const found: AiProblems = {};
    if (choice !== "off" && !model.trim()) found.model = m.ai.modelRequired;
    if (choice === "open_ai_compatible" && !/^https?:\/\/\S+$/i.test(baseUrl.trim())) {
      found.base_url = m.ai.baseUrlRequired;
    }
    if (choice === "anthropic" && !key && !keySaved) found.key = m.ai.keyRequired;
    setProblems(found);
    if (Object.keys(found).length > 0) return;

    const draft: AiUpdate =
      choice === "off"
        ? { provider: null }
        : {
            provider: choice,
            model: model.trim(),
            ...(choice === "open_ai_compatible" ? { base_url: baseUrl.trim() } : {}),
            ...(key ? { key } : {}),
          };
    setBusy(true);
    try {
      const saved = await api.saveAi(draft);
      setResource("ai", saved);
      if (isShown.current) setWarning(saved.warning);
      else if (saved.warning) notify.problem(saved.warning);
      // What was typed while it was being saved stays.
      const now = keptValue<AiFields>("ai settings") ?? form;
      if (now === form) forget("ai settings");
      else keep("ai settings", { ...now, key: clearIfSent(key)(now.key) });
      notify.say(choice === "off" ? m.ai.turnedOff : m.ai.saved);
    } catch (failure) {
      if (isShown.current) setProblems({ request: messageOf(failure) });
      else notify.problem(messageOf(failure));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card>
      <form noValidate onSubmit={save} className="space-y-5">
        <div>
          <RadioChips label={m.ai.provider} options={AI_CHOICES} value={choice} onChange={choose} />
          <p className="mt-3 text-sm text-muted-foreground">{AI_HINTS[choice]}</p>
          {choice !== "off" && (
            <p className="mt-2 text-sm text-muted-foreground">{m.ai.dataNote}</p>
          )}
        </div>
        <LeftBehind warning={warning} />
        {problems.request && (
          <Note tone="bad" alert>
            {problems.request}
          </Note>
        )}
        {choice === "open_ai_compatible" && (
          <TextField
            label={m.ai.baseUrl}
            type="url"
            value={baseUrl}
            error={problems.base_url}
            hint={m.ai.baseUrlHint}
            onChange={(event) => set({ baseUrl: event.target.value })}
          />
        )}
        {choice !== "off" && (
          <>
            <ModelChoices
              anthropic={choice === "anthropic"}
              onChoose={(suggested) => {
                set({
                  model: suggested.model,
                  // A key goes only to the address it was typed for.
                  ...(suggested.base_url && suggested.base_url !== baseUrl
                    ? { baseUrl: suggested.base_url, key: "" }
                    : {}),
                });
              }}
            />
            <TextField
              label={m.ai.model}
              autoComplete="off"
              spellCheck={false}
              value={model}
              error={problems.model}
              hint={choice === "anthropic" ? m.ai.modelHintAnthropic : m.ai.modelHintCompatible}
              onChange={(event) => set({ model: event.target.value })}
            />
            <TextField
              label={m.ai.key}
              type="password"
              autoComplete="off"
              optional={choice === "open_ai_compatible"}
              value={key}
              error={problems.key}
              hint={
                keySaved
                  ? m.ai.keySaved
                  : choice === "anthropic"
                    ? m.ai.keyHint
                    : `${m.ai.keyHintLocal} ${m.ai.keyHint}`
              }
              onChange={(event) => set({ key: event.target.value })}
            />
          </>
        )}
        <Button look="primary" type="submit" busy={busy}>
          {m.common.save}
        </Button>
      </form>
    </Card>
  );
}

/** Models that are known to work, with what to know about each. Any other name works too. */
function ModelChoices({
  anthropic,
  onChoose,
}: {
  anthropic: boolean;
  onChoose: (suggested: SuggestedModel) => void;
}) {
  const models = useAiModels();
  return (
    <Loaded resource={models} rows={1}>
      {(all) => (
        <ModelList
          models={all.filter((each) => (each.base_url === "") === anthropic)}
          onChoose={onChoose}
        />
      )}
    </Loaded>
  );
}

function ModelList({
  models,
  onChoose,
}: {
  models: SuggestedModel[];
  onChoose: (suggested: SuggestedModel) => void;
}) {
  if (models.length === 0) return null;
  return (
    <div>
      <p className="mb-1.5 text-sm font-medium">{m.ai.suggestions}</p>
      <ul className="divide-y rounded-card border">
        {models.map((each) => (
          <li key={each.model} className="flex items-center gap-4 px-4 py-3">
            <div className="min-w-0 flex-1">
              <p className="font-mono text-sm break-words">{each.model}</p>
              <p className="text-[0.8125rem] leading-snug text-muted-foreground">{each.note}</p>
            </div>
            <Button
              size="small"
              aria-label={m.ai.chooseModelLabel(each.model)}
              onClick={() => onChoose(each)}
            >
              {m.ai.chooseModel}
            </Button>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Data() {
  const notify = useNotify();
  const [busy, setBusy] = useState(false);
  const download = async () => {
    setBusy(true);
    try {
      saveFile(await api.exportCsv(), m.data.fileName(today()));
      notify.say(m.data.exported);
    } catch (error) {
      notify.problem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Heading name="data" hint={m.data.hint} />
      <Block title={m.backup.title} hint={m.backup.body}>
        <SaveBackup />
      </Block>
      <Block title={m.backup.restoreTitle} hint={m.backup.restoreBody}>
        <RestoreBackup />
      </Block>
      <Block title={m.importing.title} hint={m.importing.settingsHint}>
        <ImportLinks />
      </Block>
      <Block title={m.data.exportTitle} hint={m.data.exportBody}>
        <Button icon="download" busy={busy} onClick={() => void download()}>
          {busy ? m.data.exporting : m.data.exportButton}
        </Button>
      </Block>
      <Block title={m.data.setupTitle} hint={m.data.setupBody}>
        <LinkButton href={href("setup")} onClick={() => navigate("setup")}>
          {m.data.setupButton}
        </LinkButton>
      </Block>
      <AcceptedWords />
      <Licenses />
    </>
  );
}
