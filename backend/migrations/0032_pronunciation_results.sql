-- The dispatch count is a concurrency token, not a per-recording allowance.
ALTER TABLE speaking_reviews
    DROP CONSTRAINT speaking_reviews_az_tries_check,
    ADD CHECK (az_tries >= 0);

-- One private, bounded summary for each exact interval of an immutable upload.
-- The release transaction clears all summaries, including generated suggestions.
CREATE TABLE pronunciation_results (
    file_id BIGINT NOT NULL REFERENCES speaking_reviews(file_id) ON DELETE CASCADE,
    start_ms INTEGER NOT NULL CHECK (start_ms >= 0),
    end_ms INTEGER NOT NULL CHECK (end_ms <= 86400000 AND end_ms - start_ms BETWEEN 1000 AND 180000),
    evidence JSONB NOT NULL,
    suggestion TEXT CHECK (char_length(suggestion) BETWEEN 1 AND 1000),
    generating_until TIMESTAMPTZ,
    PRIMARY KEY (file_id, start_ms, end_ms)
);
