import { api } from "../api/client.ts";
import { m } from "../messages.ts";

/** Who made what is inside JobHelm. Their licenses fill a book, so they open on their own. */
export function Licenses() {
  return (
    <p className="text-sm text-muted-foreground">
      {m.data.licensesIntro}{" "}
      <a
        href={api.licensesAddress}
        target="_blank"
        rel="noopener"
        className="font-medium text-foreground underline underline-offset-4"
      >
        {m.data.licenses}
        <span className="sr-only"> ({m.common.opensNewTab})</span>
      </a>
    </p>
  );
}
