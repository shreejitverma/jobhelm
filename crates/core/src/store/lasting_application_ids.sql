-- AUTOINCREMENT: see lasting_job_ids.sql.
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
