import { api, messageOf } from "../api/client.ts";
import { invalidate, useResource } from "../api/store.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { Card } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";

/** Words the user said are right. There is nothing to show until there is one. */
export function AcceptedWords() {
  const notify = useNotify();
  const words = useResource("cv-words", api.acceptedWords).data ?? [];
  if (words.length === 0) return null;
  const forget = async (word: string) => {
    try {
      await api.forgetWord(word);
      await invalidate("cv-words", "review");
    } catch (error) {
      notify.problem(messageOf(error));
    }
  };
  return (
    <Card>
      <h3 className="font-bold">{m.data.words}</h3>
      <p className="mt-1 text-sm text-muted-foreground">{m.data.wordsHint}</p>
      <ul aria-label={m.data.words} className="mt-5 flex flex-wrap gap-2">
        {words.map((word) => (
          <li key={word}>
            <Button
              size="small"
              icon="close"
              aria-label={m.data.forgetWord(word)}
              onClick={() => void forget(word)}
            >
              {word}
            </Button>
          </li>
        ))}
      </ul>
    </Card>
  );
}
