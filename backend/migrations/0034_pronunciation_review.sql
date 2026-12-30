-- Occurrence indices refer to the immutable, time-ordered cues for this interval.
-- Release already deletes the entire result, including these private choices.
ALTER TABLE pronunciation_results
    ADD COLUMN excluded INTEGER[] NOT NULL DEFAULT '{}',
    ADD COLUMN revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0);
