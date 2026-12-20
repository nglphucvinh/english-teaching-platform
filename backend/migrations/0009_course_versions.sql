-- Protect edits and status changes made from older copies of the course library.
ALTER TABLE courses ADD COLUMN version BIGINT NOT NULL DEFAULT 0;
