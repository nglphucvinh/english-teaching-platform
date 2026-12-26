-- These snapshots and attempts are independent of course assessment grades.
CREATE TABLE practice_sections (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    course_id BIGINT NOT NULL,
    teacher_id BIGINT NOT NULL,
    creation_key TEXT NOT NULL,
    request JSONB NOT NULL,
    section JSONB NOT NULL,
    UNIQUE (course_id, creation_key),
    UNIQUE (id, course_id),
    FOREIGN KEY (course_id, teacher_id) REFERENCES courses(id, teacher_id)
);

CREATE TABLE practice_attempts (
    section_id BIGINT NOT NULL,
    course_id BIGINT NOT NULL,
    student_id BIGINT NOT NULL,
    number INTEGER NOT NULL CHECK (number BETWEEN 1 AND 100),
    version BIGINT NOT NULL DEFAULT 0,
    content JSONB NOT NULL,
    saved_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    deadline TIMESTAMPTZ,
    paused_at TIMESTAMPTZ,
    submitted_at TIMESTAMPTZ,
    PRIMARY KEY (section_id, student_id, number),
    FOREIGN KEY (section_id, course_id) REFERENCES practice_sections(id, course_id),
    FOREIGN KEY (course_id, student_id) REFERENCES enrollments(course_id, student_id),
    CHECK (paused_at IS NULL OR (submitted_at IS NULL AND (deadline IS NULL OR paused_at < deadline))),
    CHECK (submitted_at IS NULL OR deadline IS NULL OR submitted_at <= deadline)
);

-- A timed attempt becomes final at its deadline, even when Render is asleep.
-- The last accepted content is both the recoverable draft and the final snapshot.
CREATE VIEW practice_status AS
SELECT a.*, COALESCE(submitted_at,
    CASE WHEN paused_at IS NULL AND deadline <= statement_timestamp() THEN deadline END
) AS finished_at
FROM practice_attempts a;
