import type { Level, Workplace } from "../api/types.ts";
import type { LookingFor } from "../lib/preferences.ts";
import { m } from "../messages.ts";
import { ChipGroup, TextField } from "../ui/form.tsx";

/** The levels that a title can state. */
export const LEVELS = (Object.keys(m.levels) as Level[])
  .filter((value) => value !== "mid")
  .map((value) => ({ value, label: m.levels[value] }));
const WORKPLACES = (Object.keys(m.workplaces) as Workplace[]).map((value) => ({
  value,
  label: m.workplaces[value],
}));

/** Under which name choices that are not saved yet are kept. Settings and setup share them. */
export const LOOKING = "looking for";

export function LookingForFields({
  value,
  onChange,
}: {
  value: LookingFor;
  onChange: (value: LookingFor) => void;
}) {
  return (
    <div className="space-y-6">
      <TextField
        label={m.looking.text}
        value={value.text}
        placeholder={m.looking.textPlaceholder}
        hint={m.looking.textHint}
        onChange={(event) => onChange({ ...value, text: event.target.value })}
      />
      <TextField
        label={m.looking.place}
        value={value.place}
        placeholder={m.looking.placePlaceholder}
        hint={m.looking.placeHint}
        onChange={(event) => onChange({ ...value, place: event.target.value })}
      />
      <ChipGroup
        label={m.jobs.level}
        options={LEVELS}
        selected={value.levels}
        onChange={(levels) => onChange({ ...value, levels })}
      />
      <ChipGroup
        label={m.jobs.workplace}
        options={WORKPLACES}
        selected={value.workplaces}
        onChange={(workplaces) => onChange({ ...value, workplaces })}
      />
    </div>
  );
}
