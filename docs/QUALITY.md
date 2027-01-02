# Release bar

JobHelm should be the best free tool for a person looking for work.
A release ships only when every line below is true, with evidence.
When two goals conflict, the one higher on this list wins.

## 1. It is safe to trust

- No path loses or silently changes what a user entered. Upgrades keep their data, and a backup can be restored.
- Nothing is sent, submitted, or moved without the user's approval.
- Another website, a hostile job posting, a crafted email, or a damaged file cannot read data, run code, or crash the app.
- Passwords and keys appear only in the system's password store.

## 2. It tells the truth

- A source, folder, or check that failed is shown as failed, with what to do next.
- Suggestions say how sure they are. When JobHelm is not sure, it asks.
- The CV check never recommends claiming something untrue.

## 3. It helps within ten minutes

- Someone who has never used a terminal can install it, follow an employer, and track an application in ten minutes, with no instructions beyond the screen.
- Every screen answers "what should I do next?", including when it is empty or something went wrong.
- It serves many professions and levels equally well, not only tech.

## 4. Everyone can use it

- Works by keyboard and with a screen reader, at 200% zoom, on a phone-sized window, and with reduced motion. No axe violations.
- Words are plain, kind, and short. Job hunting is stressful, and the app should not add to it.

## 5. It is fast and light

Measured on a mid-range laptop with 10,000 stored jobs and 500 applications:

- starts in under 1 second, and every page responds in under 200 ms;
- uses under 150 MB of memory when idle;
- downloads as a file under 30 MB.

`scripts/measure.py` checks all of this.

## 6. It is built to last

- Every check in `AGENTS.md` passes on macOS, Windows, and Linux.
- Tests prove behavior. Mutation testing of the store, the reply classifier, and the CV checks leaves no surviving change that would harm a user.
- No known vulnerability in any dependency, and each dependency earns its place.
- A new contributor can run it in five minutes, and can find out why each design decision was made.

## How we check

Besides automated tests, each release gets a walkthrough by people, or reviewers acting as them, with different needs: a nurse returning to work, a new graduate, someone changing careers, a senior engineer, and a person using only a keyboard.
What stops or confuses any of them is a bug.
