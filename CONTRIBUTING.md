# Contributing to JobHelm

Thank you for helping people find work.

## Ways to help without code

- Tell us where you got stuck, or which words were unclear.
- Suggest employers in your field for the starter list.
- Report a reply that JobHelm read wrongly. Rewrite it first with invented names.

## Code

JobHelm is a Rust program with a TypeScript web app inside it.
Read [docs/DESIGN.md](docs/DESIGN.md) first: it explains the parts and the promises they keep.

```sh
npm --prefix web ci
npm --prefix web run dev:mock    # the web app with invented data, no Rust needed
npm --prefix web run build       # the web app that the next line puts inside the program
cargo run -p jobhelm             # the real app
```

Before you open a pull request, run the checks in [AGENTS.md](AGENTS.md).

- Keep a pull request to one change, and say what a user will notice.
- Add a test that fails without your change.
- Use invented people and companies in tests, examples, and screenshots.
- After any change to the dependencies, run `npm --prefix web ci && scripts/licenses.py`, which writes the licenses that every package asks to travel with the program.
- Discuss a new dependency or a new network request in an issue first.

These will not be accepted: sending applications or messages without the user's approval, tracking, collecting jobs from sites that forbid it, and anything that invents experience for a CV.
