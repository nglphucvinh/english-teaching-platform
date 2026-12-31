-- Keep only the latest dispatch per review. Evidence stays in pronunciation_results.
CREATE TABLE pronunciation_jobs (
    file_id BIGINT PRIMARY KEY REFERENCES speaking_reviews(file_id) ON DELETE CASCADE,
    id BIGINT GENERATED ALWAYS AS IDENTITY UNIQUE,
    enrollment BIGINT NOT NULL,
    start_ms INTEGER NOT NULL CHECK (start_ms >= 0),
    end_ms INTEGER NOT NULL CHECK (end_ms <= 86400000 AND end_ms - start_ms BETWEEN 1000 AND 180000),
    assessment_saved BOOLEAN NOT NULL DEFAULT FALSE,
    started_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    finished_at TIMESTAMPTZ,
    error_status INTEGER,
    feedback_issue JSONB
);

-- A lost worker must not block a review forever or trigger a second paid request.
-- If the Azure write succeeded before a coaching interruption, keep it available.
CREATE VIEW pronunciation_job_status AS
SELECT j.*, CASE
    WHEN j.finished_at IS NULL AND j.started_at > now() - interval '7 minutes' THEN 'working'
    WHEN j.assessment_saved THEN 'ready'
    ELSE 'failed' END AS state
FROM pronunciation_jobs j;
