-- Only the current private working copy is recoverable. Versions never repeat,
-- even when cleanup has removed a previous copy of the same draft.
CREATE SEQUENCE work_draft_version;
CREATE TABLE work_drafts (
    owner_id BIGINT NOT NULL REFERENCES app_users(id),
    course_id BIGINT NOT NULL REFERENCES courses(id),
    kind TEXT NOT NULL CHECK (kind IN ('answers','homework','grade','review')),
    item_id BIGINT NOT NULL,
    part BIGINT NOT NULL CHECK (part > 0),
    version BIGINT NOT NULL DEFAULT nextval('work_draft_version'),
    content JSONB NOT NULL,
    saved_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (owner_id,course_id,kind,item_id,part)
);
CREATE INDEX draft_retention ON work_drafts(saved_at);

ALTER TABLE enrollments ADD COLUMN extra_minutes INTEGER NOT NULL DEFAULT 0
    CHECK (extra_minutes BETWEEN 0 AND 240);

-- An attempt's clock outlives its working copy and cannot be restarted.
CREATE TABLE assessment_starts (
    assessment_id BIGINT NOT NULL,
    student_id BIGINT NOT NULL,
    course_id BIGINT NOT NULL,
    minutes INTEGER NOT NULL CHECK (minutes BETWEEN 1 AND 720),
    deadline TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (assessment_id, student_id),
    FOREIGN KEY (assessment_id,course_id) REFERENCES assessments(id,course_id),
    FOREIGN KEY (course_id,student_id) REFERENCES enrollments(course_id,student_id)
);
