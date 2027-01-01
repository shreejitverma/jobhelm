-- Marks the file as JobHelm's: "JHLM".
PRAGMA application_id = 1246252109;

-- AUTOINCREMENT: a page left open must never mean something newer by an old id.

-- Saved CVs. What a CV holds is up to the program; the store keeps it as JSON.
CREATE TABLE cvs (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT    NOT NULL UNIQUE,
    file_name  TEXT    NOT NULL,
    content    TEXT    NOT NULL,
    is_main    INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;
CREATE UNIQUE INDEX one_main_cv ON cvs (is_main) WHERE is_main = 1;
INSERT INTO cvs (name, file_name, content, is_main, created_at, updated_at)
SELECT
    coalesce(nullif(json_extract(value, '$.file_name'), ''), 'My CV'),
    coalesce(json_extract(value, '$.file_name'), ''),
    value,
    1,
    unixepoch() * 1000000,
    unixepoch() * 1000000
FROM settings WHERE key = 'cv' AND json_valid(value) AND json_type(value) = 'object';
-- One that could not be read stays where it is.
DELETE FROM settings WHERE key = 'cv' AND EXISTS (SELECT 1 FROM cvs);

-- What the user remembered when a question was put to them. Private notes: a
-- CV never changes because of them.
CREATE TABLE cv_answers (
    cv_id      INTEGER NOT NULL REFERENCES cvs (id) ON DELETE CASCADE,
    question   TEXT    NOT NULL,
    answer     TEXT    NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (cv_id, question)
) STRICT, WITHOUT ROWID;

CREATE TABLE imports (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    file_name TEXT    NOT NULL,
    at        INTEGER NOT NULL
) STRICT;

ALTER TABLE applications ADD COLUMN found_through TEXT;
ALTER TABLE applications ADD COLUMN worked_there_before INTEGER NOT NULL DEFAULT 0;
ALTER TABLE applications ADD COLUMN cv_id INTEGER REFERENCES cvs (id) ON DELETE SET NULL;
ALTER TABLE applications ADD COLUMN cv_name TEXT;
ALTER TABLE applications ADD COLUMN import_id INTEGER REFERENCES imports (id) ON DELETE SET NULL;
-- It came from a file as closed, and the file does not say how far it got before.
ALTER TABLE applications ADD COLUMN path_unknown INTEGER NOT NULL DEFAULT 0;
CREATE INDEX applications_by_cv ON applications (cv_id);
CREATE INDEX applications_by_import ON applications (import_id);

CREATE TABLE people (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT    NOT NULL,
    company     TEXT    NOT NULL,
    company_key TEXT    NOT NULL, -- the company's words without endings such as "Ltd"
    role        TEXT    NOT NULL,
    known_from  TEXT    NOT NULL,
    contact     TEXT    NOT NULL,
    notes       TEXT    NOT NULL,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;
CREATE INDEX people_by_company ON people (company_key);

-- Who can help with which application, and whether the user asked them to.
CREATE TABLE application_people (
    application_id  INTEGER NOT NULL REFERENCES applications (id) ON DELETE CASCADE,
    person_id       INTEGER NOT NULL REFERENCES people (id) ON DELETE CASCADE,
    asked_on        TEXT,
    follow_up_done  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (application_id, person_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX application_people_by_person ON application_people (person_id);

ALTER TABLE jobs ADD COLUMN described_at INTEGER;
-- The last time its service was asked for the description, whether that worked or not.
ALTER TABLE jobs ADD COLUMN description_asked_at INTEGER;

-- The list of jobs reads everything it filters by from here, and a posting's long
-- text only when the user typed a word to look for.
CREATE INDEX open_jobs ON jobs (listed_on DESC, id DESC, location, level, workplace, pay)
    WHERE closed_at IS NULL AND hidden = 0;
