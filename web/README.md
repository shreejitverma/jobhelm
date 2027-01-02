# JobHelm web app

The dashboard: React, TypeScript, Vite, and Tailwind.
The server embeds `dist/`, so `npm run build` comes before building the `jobhelm` binary.

| Command            | What it does                                                                       |
| ------------------ | ---------------------------------------------------------------------------------- |
| `npm run dev:mock` | The whole app at `http://127.0.0.1:5180` with made-up data and no server           |
| `npm run dev`      | The app against a running `jobhelm`; set `JOBHELM_URL` when it is not on port 4627 |
| `npm run check`    | Types, lint, and format; `npm run fix` applies what it can                         |
| `npm test`         | Behavior tests against the in-page mock server                                     |
| `npm run build`    | The production build, then `scripts/check-build.mjs`                               |

With `dev:mock`, add one of these before the `#` in the address: `?mock=empty` (a new user), `?mock=ai` (AI connected), `?mock=down` (JobHelm not answering), or `?mock=errors`.

## Where things are

- `src/messages.ts` holds every word on screen.
- `src/api/client.ts` is the only place that sends requests, and `src/api/store.ts` caches the answers.
- `src/api/generated/` comes from Rust (`cargo test` writes it), and `src/api/types.ts` names every type in one place.
- `src/app/` has parts shared by pages, `src/pages/` the pages, and `src/ui/` the basic controls.
- `src/mock/` is a stand-in server for `dev:mock` and the tests. It never reaches the production build.

## Rules that are easy to break

- The page runs under a strict Content-Security-Policy: no inline scripts, no inline styles in HTML, no `data:` assets, and nothing from other sites. The build check covers what it can see.
- `public/theme.js` sets the theme before the first paint. It is a file of its own because inline scripts are blocked.
- Job descriptions, emails, and AI text are shown as plain text, and a link from outside is used only when it starts with `http://` or `https://`.
- Theme, setup, and "what you want" are kept in the browser. Everything else is in JobHelm's database.
- Text that was typed and not saved goes through `src/lib/kept.ts`: it stays in memory when another page is opened, and never reaches the browser's storage, because it can be a password or a CV.
- After a conflict, show `src/app/conflict.tsx` and wait for the choice. Never take over the newer version's `updated_at` before the user has seen what changed.
- "Nothing new" may only be said after a check that counts: see `mailCheck` and `boardsCheck` in `src/app/data.ts`. Data that failed to load is shown as failed, never as empty.
- Dates use `DateField`. A half-filled date reads as empty, and only the field itself knows.
- Messages are drawn inside the dialog in front (`useOpenDialogs` in `src/ui/dialog.tsx`), because the browser lets nobody reach what is behind it.
- After a slow answer, use `forgetSaved` and `useShown`: the user may have typed something new, or left the page.
- A busy button stays focusable, and a list keeps the focus when a row goes (`src/ui/rows.ts`), so that keyboard users keep their place.
