import { useState } from "react";
import { api } from "../api/client.ts";
import { useResource } from "../api/store.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { Dialog } from "../ui/dialog.tsx";
import { Loaded, PlainText } from "../ui/layout.tsx";

/** The notices that the licenses of built-in data ask to be shown. */
export function Licenses() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button look="quiet" size="small" onClick={() => setOpen(true)}>
        {m.data.licenses}
      </Button>
      {open && <LicenseDialog onClose={() => setOpen(false)} />}
    </>
  );
}

function LicenseDialog({ onClose }: { onClose: () => void }) {
  const text = useResource("licenses", api.licenses);
  return (
    <Dialog side title={m.data.licenses} onClose={onClose}>
      <Loaded resource={text}>
        {(notices) => <PlainText text={notices} className="font-mono text-xs" />}
      </Loaded>
    </Dialog>
  );
}
