import type { Application, Suggestion } from "../api/types.ts";
import { m } from "../messages.ts";

/** Who wrote, as people would say it. */
export function senderOf(suggestion: Suggestion): string {
  return suggestion.reply.from_name || suggestion.reply.from_address;
}

/** The suggestion as one plain sentence. */
export function describe(suggestion: Suggestion, application: Application | undefined): string {
  if (!application) return m.inbox.suggestUnmatched;
  if (suggestion.proposed_stage === null || suggestion.proposed_stage === application.stage) {
    return m.inbox.suggestNone(application.company, m.stages[application.stage]);
  }
  return m.inbox.suggestMove(
    application.company,
    m.stages[application.stage],
    m.stages[suggestion.proposed_stage],
  );
}
