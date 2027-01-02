import type { Application, Suggestion } from "../api/types.ts";
import { hasReached, SIGNAL_STAGES } from "../lib/stages.ts";
import { m } from "../messages.ts";

/** Who wrote, as people would say it. */
export function senderOf(suggestion: Suggestion): string {
  return suggestion.reply.from_name || suggestion.reply.from_address;
}

/**
 * True when an email says nothing new, because the application has already got where the email says.
 * Otherwise an email without a proposal may still matter, and only the user can tell.
 */
export function saysNothingNew(suggestion: Suggestion, application: Application): boolean {
  const said = SIGNAL_STAGES[suggestion.reply.signal];
  return said !== null && hasReached(application.stage, said);
}

/** The suggestion as one plain sentence. */
export function describe(suggestion: Suggestion, application: Application | undefined): string {
  if (!application) return m.inbox.suggestUnmatched;
  if (suggestion.proposed_stage === null || suggestion.proposed_stage === application.stage) {
    return saysNothingNew(suggestion, application)
      ? m.inbox.suggestNone(application.company, m.stages[application.stage])
      : m.inbox.suggestReading(application.company, m.stages[application.stage]);
  }
  return m.inbox.suggestMove(
    application.company,
    m.stages[application.stage],
    m.stages[suggestion.proposed_stage],
  );
}
