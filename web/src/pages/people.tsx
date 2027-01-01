import { useState } from "react";
import type { Person } from "../api/types.ts";
import { usePeople } from "../app/data.ts";
import { PeopleList, PersonDialog } from "../app/people.tsx";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { EmptyState, PageHeader } from "../ui/layout.tsx";

export function PeoplePage() {
  const people = usePeople();
  const [open, setOpen] = useState<Person | "new" | null>(null);
  const add = (
    <Button look="primary" icon="plus" onClick={() => setOpen("new")}>
      {m.people.add}
    </Button>
  );
  const empty = people.data?.length === 0;
  return (
    <>
      <PageHeader title={m.pages.people} intro={m.people.intro} actions={!empty && add} />
      {empty ? (
        <EmptyState icon="people" title={m.people.emptyTitle} body={m.people.emptyBody}>
          {add}
        </EmptyState>
      ) : (
        <PeopleList onOpen={setOpen} />
      )}
      {open !== null && (
        <PersonDialog person={open === "new" ? null : open} onClose={() => setOpen(null)} />
      )}
    </>
  );
}
