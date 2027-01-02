import { type FormEvent, useState } from "react";
import { api, messageOf } from "../api/client.ts";
import { invalidate, setResource } from "../api/store.ts";
import { formatAgo } from "../lib/format.ts";
import { useKept } from "../lib/kept.ts";
import { useShown } from "../lib/shown.ts";
import { m } from "../messages.ts";
import { MailFailures, useMailSync } from "../pages/inbox.tsx";
import { Button, ExternalLink, IconButton } from "../ui/button.tsx";
import { ConfirmDialog } from "../ui/dialog.tsx";
import { clearIfSent, RadioChips, TextField } from "../ui/form.tsx";
import { LeftBehind, Loaded, Note, RowList } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { useMail } from "./data.ts";
import domains from "./mail-domains.json";

type Known = keyof typeof m.mail.providers;
type Provider = Known | "outlook" | "other";

const DOMAINS = domains as Record<string, Provider>;

const PASSWORD_PAGES: Record<Known, string> = {
  gmail: "https://myaccount.google.com/apppasswords",
  icloud: "https://account.apple.com",
  yahoo: "https://login.yahoo.com/account/security",
  fastmail: "https://app.fastmail.com/settings/security",
};

const PROVIDERS: { value: Provider; label: string }[] = [
  { value: "gmail", label: m.mail.providers.gmail.name },
  { value: "icloud", label: m.mail.providers.icloud.name },
  { value: "yahoo", label: m.mail.providers.yahoo.name },
  { value: "outlook", label: "Outlook" },
  { value: "fastmail", label: m.mail.providers.fastmail.name },
  { value: "other", label: m.mail.otherProvider },
];

export function MailAccounts() {
  const mail = useMail();
  const { busy, sync } = useMailSync();
  const [asking, setAsking] = useState<string | null>(null);
  return (
    <Loaded resource={mail} rows={1}>
      {(status) => (
        <div className="space-y-4">
          {status.accounts.length === 0 ? (
            <p className="text-sm text-muted-foreground">{m.mail.none}</p>
          ) : (
            <>
              <RowList label={m.mail.accounts}>
                {status.accounts.map((account) => (
                  <li key={account.address} className="flex items-center gap-3 px-4 py-3 sm:px-5">
                    <div className="min-w-0 flex-1">
                      <p className="font-semibold break-all">{account.address}</p>
                      <p className="label-mono mt-1">{m.mail.server(account.host, account.port)}</p>
                    </div>
                    <IconButton
                      icon="trash"
                      label={m.mail.remove(account.address)}
                      onClick={() => setAsking(account.address)}
                    />
                  </li>
                ))}
              </RowList>
              <div className="flex flex-wrap items-center gap-4">
                <Button icon="refresh" busy={busy} onClick={() => void sync()}>
                  {busy ? m.inbox.checking : m.inbox.check}
                </Button>
                <span className="label-mono">
                  {status.last_sync
                    ? m.mail.lastSync(formatAgo(status.last_sync))
                    : m.mail.neverSynced}
                </span>
              </div>
            </>
          )}
          {status.failures.length > 0 && <MailFailures mail={status} link={false} />}
          {asking && <Disconnect address={asking} onClose={() => setAsking(null)} />}
        </div>
      )}
    </Loaded>
  );
}

function Disconnect({ address, onClose }: { address: string; onClose: () => void }) {
  const notify = useNotify();
  const isShown = useShown();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const remove = async () => {
    setBusy(true);
    try {
      await api.removeMailAccount(address);
      notify.say(m.mail.removed);
      onClose();
      await invalidate("mail", "suggestions");
    } catch (failure) {
      if (isShown.current) setError(messageOf(failure));
      else notify.problem(messageOf(failure));
      setBusy(false);
    }
  };
  return (
    <ConfirmDialog
      title={m.mail.removeTitle}
      body={m.mail.removeBody(address)}
      confirm={m.mail.removeConfirm}
      busy={busy}
      error={error}
      onConfirm={() => void remove()}
      onCancel={onClose}
    />
  );
}

type Problems = { address?: string; password?: string; port?: string; request?: string };

type NewAccount = {
  provider: Provider;
  /** What the user picked, for when the address does not tell. */
  chosen: Provider;
  address: string;
  password: string;
  host: string;
  port: string;
};
const NEW_ACCOUNT: NewAccount = {
  provider: "gmail",
  chosen: "gmail",
  address: "",
  password: "",
  host: "",
  port: "",
};

export function ConnectMail() {
  const notify = useNotify();
  const [form, setForm] = useKept("mail account", NEW_ACCOUNT, (now) =>
    [now.address, now.password, now.host, now.port].some(Boolean),
  );
  const { provider, address, password, host, port } = form;
  const set = (change: Partial<NewAccount>) => setForm((now) => ({ ...now, ...change }));
  const [problems, setProblems] = useState<Problems>({});
  const [busy, setBusy] = useState(false);
  const [warning, setWarning] = useState<string>();
  const isShown = useShown();

  /** A server typed for one provider must not get the password of another. */
  const show = (next: Provider) => {
    if (next === provider) return;
    set({ provider: next, host: "", port: "" });
    setProblems({});
  };
  const choose = (next: Provider) => {
    set({ chosen: next });
    show(next);
  };

  const canConnect = provider !== "outlook";

  const connect = async (event: FormEvent) => {
    event.preventDefault();
    if (!canConnect) return;
    const server = provider === "other" ? { host: host.trim(), port: port.trim() } : null;
    const found: Problems = {};
    if (!/^\S+@\S+\.\S+$/.test(address.trim())) found.address = m.mail.addressRequired;
    if (!password) found.password = m.mail.passwordRequired;
    const number = Number(server?.port);
    if (server?.port && !(Number.isInteger(number) && number > 0 && number < 65536)) {
      found.port = m.mail.portInvalid;
    }
    setProblems(found);
    if (Object.keys(found).length > 0) return;
    setBusy(true);
    setWarning(undefined);
    try {
      const status = await api.addMailAccount({
        address: address.trim(),
        password,
        ...(server?.host ? { host: server.host } : {}),
        ...(server?.port ? { port: number } : {}),
      });
      setResource("mail", status);
      if (isShown.current) setWarning(status.warning);
      else if (status.warning) notify.problem(status.warning);
      notify.say(m.mail.connected(address.trim()));
      setForm((now) => ({
        ...now,
        address: clearIfSent(address)(now.address),
        password: clearIfSent(password)(now.password),
        host: clearIfSent(host)(now.host),
        port: clearIfSent(port)(now.port),
      }));
    } catch (failure) {
      if (isShown.current) setProblems({ request: messageOf(failure) });
      else notify.problem(messageOf(failure));
    } finally {
      setBusy(false);
    }
  };

  const onAddress = (value: string) => {
    set({ address: value });
    const domain = value.split("@")[1]?.trim().toLowerCase();
    const known = domain ? DOMAINS[domain] : undefined;
    // "sam@live.co" can go on, so a guess lasts only as long as the address fits it.
    show(known ?? form.chosen);
  };

  return (
    <form noValidate onSubmit={connect} className="space-y-6">
      <LeftBehind warning={warning} />
      <RadioChips label={m.mail.provider} options={PROVIDERS} value={provider} onChange={choose} />
      {canConnect && <Steps provider={provider} />}
      {problems.request && (
        <Note tone="bad" alert>
          {problems.request}
        </Note>
      )}
      {/* The address stays where it is, because typing it is what can rule the rest out. */}
      <div className="grid grid-cols-1 gap-5 sm:grid-cols-2">
        <TextField
          label={m.mail.address}
          type="email"
          autoComplete="email"
          value={address}
          error={problems.address}
          onChange={(event) => onAddress(event.target.value)}
        />
        {canConnect && (
          <TextField
            label={provider === "other" ? m.mail.passwordPlain : m.mail.password}
            type="password"
            // An app password is made for JobHelm, so the browser should not offer a saved one.
            autoComplete="off"
            value={password}
            error={problems.password}
            hint={m.mail.passwordHint}
            onChange={(event) => set({ password: event.target.value })}
          />
        )}
      </div>
      {!canConnect && (
        <Note tone="warn" title={m.mail.outlookTitle} alert>
          {m.mail.outlookBody}
        </Note>
      )}
      {provider === "other" && (
        <fieldset>
          <legend className="text-sm font-medium">{m.mail.advanced}</legend>
          <p className="mt-1 mb-3 text-[0.8125rem] text-muted-foreground">{m.mail.advancedHint}</p>
          <div className="grid grid-cols-1 gap-5 sm:grid-cols-[1fr_8rem]">
            <TextField
              label={m.mail.host}
              optional
              placeholder="imap.example.com"
              value={host}
              onChange={(event) => set({ host: event.target.value })}
            />
            <TextField
              label={m.mail.port}
              optional
              inputMode="numeric"
              placeholder="993"
              value={port}
              error={problems.port}
              onChange={(event) => set({ port: event.target.value })}
            />
          </div>
        </fieldset>
      )}
      {canConnect && (
        <Button look="primary" type="submit" busy={busy}>
          {busy ? m.mail.connecting : m.mail.connect}
        </Button>
      )}
    </form>
  );
}

function Steps({ provider }: { provider: Known | "other" }) {
  const known = provider === "other" ? null : m.mail.providers[provider];
  const { name, steps } = known ?? m.mail.otherSteps;
  return (
    <div className="rounded-card border bg-background p-5">
      <h4 className="font-semibold">{m.mail.howTo(name)}</h4>
      <p className="mt-1 text-sm leading-relaxed text-muted-foreground">{m.mail.whatIs}</p>
      <ol className="mt-4 space-y-3">
        {steps.map((step, index) => (
          <li key={step} className="flex gap-3 text-sm leading-relaxed">
            <span
              aria-hidden="true"
              className="flex size-6 shrink-0 items-center justify-center rounded border font-mono text-xs text-accent"
            >
              {index + 1}
            </span>
            {step}
          </li>
        ))}
      </ol>
      {known && provider !== "other" && (
        <ExternalLink
          href={PASSWORD_PAGES[provider]}
          look="secondary"
          size="small"
          className="mt-4"
        >
          {known.link}
        </ExternalLink>
      )}
      {known && (
        <div className="mt-4 space-y-2 text-sm leading-relaxed text-muted-foreground">
          <p>{known.stuck}</p>
          {known.later && <p>{known.later}</p>}
        </div>
      )}
    </div>
  );
}
