-- AUTOINCREMENT here and in applications: a page left open must never mean something
-- newer by the id of something that was deleted.
CREATE TABLE jobs (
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
    description TEXT    NOT NULL,
    search_text TEXT    NOT NULL, -- lowercase title, company, location, and description
    listed_on   TEXT    NOT NULL, -- posted_on, or the day it was first seen
    first_seen  INTEGER NOT NULL,
    closed_at   INTEGER,
    hidden      INTEGER NOT NULL DEFAULT 0,
    UNIQUE (source, external_id)
) STRICT;
CREATE INDEX jobs_by_day ON jobs (listed_on DESC, id DESC);
CREATE INDEX jobs_by_url ON jobs (url);

CREATE TABLE applications (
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
    updated_at     INTEGER NOT NULL
) STRICT;

CREATE TABLE history (
    id             INTEGER PRIMARY KEY,
    application_id INTEGER NOT NULL REFERENCES applications (id) ON DELETE CASCADE,
    from_stage     TEXT,
    to_stage       TEXT    NOT NULL,
    at             INTEGER NOT NULL,
    by_email       INTEGER NOT NULL
) STRICT;
CREATE INDEX history_by_application ON history (application_id, id);

-- Decided messages stay, so that reading the mailbox again does not bring them back.
CREATE TABLE replies (
    id             INTEGER PRIMARY KEY,
    message_id     TEXT    NOT NULL UNIQUE,
    account        TEXT    NOT NULL,
    from_name      TEXT    NOT NULL,
    from_address   TEXT    NOT NULL,
    subject        TEXT    NOT NULL,
    snippet        TEXT    NOT NULL,
    received_at    INTEGER NOT NULL,
    signal         TEXT    NOT NULL,
    queued_at      INTEGER NOT NULL,
    decided_at     INTEGER,
    application_id INTEGER REFERENCES applications (id) ON DELETE SET NULL
) STRICT;
CREATE INDEX replies_by_application ON replies (application_id);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;
