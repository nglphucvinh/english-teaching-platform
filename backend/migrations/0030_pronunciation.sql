-- A grant covers only one immutable recording and one selected learner interval.
-- Existing transcription permissions and previous enrollments confer no Azure access.
ALTER TABLE speaking_reviews
    ADD COLUMN az_version BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN az_start_ms INTEGER,
    ADD COLUMN az_end_ms INTEGER,
    ADD COLUMN az_enrollment BIGINT,
    ADD COLUMN az_granted BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN az_tries INTEGER NOT NULL DEFAULT 0 CHECK (az_tries BETWEEN 0 AND 3),
    ADD CONSTRAINT pronunciation_clip CHECK (
        (az_start_ms IS NULL AND az_end_ms IS NULL AND az_enrollment IS NULL AND NOT az_granted)
        OR (az_start_ms IS NOT NULL AND az_end_ms IS NOT NULL AND az_enrollment IS NOT NULL
            AND az_start_ms >= 0 AND az_end_ms <= 86400000
            AND az_end_ms - az_start_ms BETWEEN 1000 AND 60000 AND released IS NULL)
    );

-- One resource shared by all replicas. No user identifiers, audio, words or scores.
CREATE TABLE pronunciation_budget (
    singleton BOOLEAN PRIMARY KEY DEFAULT true CHECK (singleton),
    period DATE NOT NULL,
    used_seconds INTEGER NOT NULL DEFAULT 0,
    lease BIGINT NOT NULL DEFAULT 0,
    busy_until TIMESTAMPTZ
);
INSERT INTO pronunciation_budget(period) VALUES (DATE '1970-01-01');
