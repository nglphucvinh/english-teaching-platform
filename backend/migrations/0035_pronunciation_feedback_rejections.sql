-- Fixed validation codes only. Reuse them when a teacher retries after reopening
-- a private clip. Releasing feedback already deletes the entire result.
ALTER TABLE pronunciation_results
    ADD COLUMN feedback_rejections JSONB NOT NULL DEFAULT '{}';
