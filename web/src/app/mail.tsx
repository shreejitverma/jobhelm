import { type FormEvent, useState } from "react";
import { api, messageOf } from "../api/client.ts";
import { invalidate, setResource } from "../api/store.ts";
import { formatAgo } from "../lib/format.ts";
import { m } from "../messages.ts";
import { MailFailures, useMailSync } from "../pages/inbox.tsx";
import { Button, ExternalLink, IconButton } from "../ui/button.tsx";
import { ConfirmDialog } from "../ui/dialog.tsx";
import { clearIfSent, RadioChips, TextField } from "../ui/form.tsx";
import { Loaded, Note, RowList } from "../ui/layout.tsx";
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
      setError(messageOf(failure));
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

export function ConnectMail({ onConnected }: { onConnected?: () => void }) {
  const notify = useNotify();
  const [provider, setProvider] = useState<Provider>("gmail");
  const [address, setAddress] = useState("");
  const [password, setPassword] = useState("");
  const [host, setHost] = useState("");
  const [port, setPort] = useState("");
  const [problems, setProblems] = useState<Problems>({});
  const [busy, setBusy] = useState(false);

  const clearServer = () => {
    setHost("");
    setPort("");
  };
  /** A server typed for one provider must not get the password of another. */
  const choose = (next: Provider) => {
    if (next === provider) return;
    setProvider(next);
    clearServer();
    setProblems({});
  };

  const connect = async (event: FormEvent) => {
    event.preventDefault();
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
    try {
      const status = await api.addMailAccount({
        address: address.trim(),
        password,
        ...(server?.host ? { host: server.host } : {}),
        ...(server?.port ? { port: number } : {}),
      });
      setResource("mail", status);
      notify.say(m.mail.connected(address.trim()));
      setAddress(clearIfSent(address));
      setPassword(clearIfSent(password));
      setHost(clearIfSent(host));
      setPort(clearIfSent(port));
      onConnected?.();
    } catch (failure) {
      setProblems({ request: messageOf(failure) });
    } finally {
      setBusy(false);
    }
  };

  const onAddress = (value: string) => {
    setAddress(value);
    const domain = value.split("@")[1]?.trim().toLowerCase();
    const known = domain ? DOMAINS[domain] : undefined;
    if (known) choose(known);
  };

  return (
    <form noValidate onSubmit={connect} className="space-y-6">
      <RadioChips label={m.mail.provider} options={PROVIDERS} value={provider} onChange={choose} />
      {provider === "outlook" ? (
        <Note tone="warn" title={m.mail.outlookTitle}>
          {m.mail.outlookBody}
        </Note>
      ) : (
        <>
          <Steps provider={provider} />
          {problems.request && (
            <Note tone="bad" alert>
              {problems.request}
            </Note>
          )}
          <div className="grid gap-5 sm:grid-cols-2">
            <TextField
              label={m.mail.address}
              type="email"
              autoComplete="email"
              value={address}
              error={problems.address}
              onChange={(event) => onAddress(event.target.value)}
            />
            <TextField
              label={provider === "other" ? m.mail.passwordPlain : m.mail.password}
              type="password"
              // An app password is made for JobHelm, so the browser should not offer a saved one.
              autoComplete="off"
              value={password}
              error={problems.password}
              hint={m.mail.passwordHint}
              onChange={(event) => setPassword(event.target.value)}
            />
          </div>
          {provider === "other" && (
            <fieldset>
              <legend className="text-sm font-medium">{m.mail.advanced}</legend>
              <p className="mt-1 mb-3 text-[0.8125rem] text-muted-foreground">
                {m.mail.advancedHint}
              </p>
              <div className="grid gap-5 sm:grid-cols-[1fr_8rem]">
                <TextField
                  label={m.mail.host}
                  optional
                  placeholder="imap.example.com"
                  value={host}
                  onChange={(event) => setHost(event.target.value)}
                />
                <TextField
                  label={m.mail.port}
                  optional
                  inputMode="numeric"
                  placeholder="993"
                  value={port}
                  error={problems.port}
                  onChange={(event) => setPort(event.target.value)}
                />
              </div>
            </fieldset>
          )}
          <Button look="primary" type="submit" busy={busy}>
            {busy ? m.mail.connecting : m.mail.connect}
          </Button>
        </>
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
