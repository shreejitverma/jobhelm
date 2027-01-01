-- When a read last listed each posting, so that postings from feeds can age out.
ALTER TABLE jobs ADD COLUMN last_listed INTEGER NOT NULL DEFAULT 0;
UPDATE jobs SET last_listed = first_seen;
