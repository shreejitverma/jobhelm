-- AUTOINCREMENT: a page left open must never mean something newer by the id of
-- something that was deleted. SQLite can only add it by making the table again.
CREATE TABLE new_jobs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    source      TEXT    NOT NULL,
    external_id TEXT    NOT NULL,
    company     TEXT    NOT NULL,
    title       TEXT    NOT NULL,
    url         TEXT    NOT NULL,
    location    TEXT    NOT NULL,
    workplace   TEXT,
    level       TEXT,
    posted_on   TEXT,
    pay         TEXT,             -- as the source wrote it
    description TEXT    NOT NULL,
    search_text TEXT    NOT NULL, -- lowercase title, company, location, and description
    listed_on   TEXT    NOT NULL, -- posted_on, or the day it was first seen
    first_seen  INTEGER NOT NULL,
    last_listed INTEGER NOT NULL DEFAULT 0,
    closed_at   INTEGER,
    hidden      INTEGER NOT NULL DEFAULT 0,
    described_at         INTEGER,
    description_asked_at INTEGER, -- whether that worked or not
    UNIQUE (source, external_id)
) STRICT;
INSERT INTO new_jobs (id, source, external_id, company, title, url, location, workplace, level,
    posted_on, pay, description, search_text, listed_on, first_seen, last_listed, closed_at,
    hidden, described_at, description_asked_at)
SELECT id, source, external_id, company, title, url, location, workplace, level,
    posted_on, pay, description, search_text, listed_on, first_seen, last_listed, closed_at,
    hidden, described_at, description_asked_at
FROM jobs ORDER BY id;
DROP TABLE jobs;
ALTER TABLE new_jobs RENAME TO jobs;
CREATE INDEX jobs_by_day ON jobs (listed_on DESC, id DESC);
CREATE INDEX jobs_by_url ON jobs (url);
CREATE INDEX open_jobs ON jobs (listed_on DESC, id DESC, location, level, workplace, pay)
    WHERE closed_at IS NULL AND hidden = 0;

CREATE TABLE new_applications (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    job_id         INTEGER UNIQUE REFERENCES jobs (id) ON DELETE SET NULL,
    company        TEXT    NOT NULL,
    role           TEXT    NOT NULL,
    url            TEXT    NOT NULL,
    stage          TEXT    NOT NULL,
    applied_on     TEXT,
    next_action    TEXT    NOT NULL,
    next_action_on TEXT,
    notes          TEXT    NOT NULL,
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL,
    found_through  TEXT,
    worked_there_before INTEGER NOT NULL DEFAULT 0,
    cv_id          INTEGER REFERENCES cvs (id) ON DELETE SET NULL,
    cv_name        TEXT,
    import_id      INTEGER REFERENCES imports (id) ON DELETE SET NULL,
    -- It came from a file as closed, and the file does not say how far it got before.
    path_unknown   INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO new_applications (id, job_id, company, role, url, stage, applied_on, next_action,
    next_action_on, notes, created_at, updated_at, found_through, worked_there_before, cv_id,
    cv_name, import_id, path_unknown)
SELECT id, job_id, company, role, url, stage, applied_on, next_action,
    next_action_on, notes, created_at, updated_at, found_through, worked_there_before, cv_id,
    cv_name, import_id, path_unknown
FROM applications ORDER BY id;
DROP TABLE applications;
ALTER TABLE new_applications RENAME TO applications;
CREATE INDEX applications_by_cv ON applications (cv_id);
CREATE INDEX applications_by_import ON applications (import_id);
