import { api, messageOf } from "../api/client.ts";
import { invalidate, useResource } from "../api/store.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { Card, Loaded } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";

/** Words the user said are right. There is nothing to show until there is one. */
export function AcceptedWords() {
  const notify = useNotify();
  const words = useResource("cv-words", api.acceptedWords);
  // Nothing is shown while it loads, because there is often nothing. A failure is.
  if (words.data ? words.data.length === 0 : words.error === undefined) return null;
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
      <div className="mt-5">
        <Loaded resource={words}>
          {(all) => (
            <ul aria-label={m.data.words} className="flex flex-wrap gap-2">
              {all.map((word) => (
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
          )}
        </Loaded>
      </div>
    </Card>
  );
}
