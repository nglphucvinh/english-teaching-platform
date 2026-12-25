-- Older homework has no reliable skill tag. Audio tasks already identify Speaking.
ALTER TABLE assignments ADD COLUMN skill TEXT NOT NULL DEFAULT 'homework'
    CHECK (skill IN ('reading','listening','writing','grammar','vocabulary','participation','homework'));

CREATE TABLE grading_comments (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    teacher_id BIGINT NOT NULL REFERENCES app_users(id),
    body TEXT NOT NULL CHECK (length(body) BETWEEN 1 AND 500),
    UNIQUE (teacher_id, body)
);

CREATE INDEX pending_homework ON assignment_attempts(course_id, submitted_at)
    WHERE reviewed_at IS NULL;
CREATE INDEX pending_assessments ON assessment_submissions(course_id, submitted_at)
    WHERE score IS NULL;
