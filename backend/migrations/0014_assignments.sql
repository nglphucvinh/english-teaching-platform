-- Until a form is saved, its optional file remains in the existing cleanup queue.
ALTER TABLE material_cleanup
    ADD COLUMN upload_id BIGINT GENERATED ALWAYS AS IDENTITY UNIQUE,
    ADD COLUMN uploader_id BIGINT REFERENCES app_users(id),
    ADD COLUMN assignment_id BIGINT,
    ADD COLUMN upload_key TEXT,
    ADD COLUMN content_digest BYTEA,
    ADD COLUMN filename TEXT;
CREATE INDEX pending_assignment_uploads ON material_cleanup(course_id, uploader_id, upload_key)
    WHERE upload_key IS NOT NULL;
ALTER TABLE courses ADD UNIQUE(id, teacher_id);

CREATE TABLE assignment_files (
    id BIGINT PRIMARY KEY,
    course_id BIGINT NOT NULL REFERENCES courses(id),
    uploader_id BIGINT NOT NULL REFERENCES app_users(id),
    assignment_id BIGINT,
    upload_key TEXT NOT NULL,
    content_digest BYTEA NOT NULL,
    -- Only teacher resources (no assignment yet) can be used as a prompt.
    resource_owner BIGINT GENERATED ALWAYS AS
        (CASE WHEN assignment_id IS NULL THEN uploader_id END) STORED,
    UNIQUE(id, course_id, resource_owner),
    UNIQUE(id, course_id, uploader_id, assignment_id),
    UNIQUE(course_id, uploader_id, upload_key),
    object_key TEXT NOT NULL UNIQUE,
    filename TEXT NOT NULL,
    size_bytes BIGINT NOT NULL CHECK(size_bytes BETWEEN 1 AND 209715200)
);
CREATE INDEX assignment_file_course ON assignment_files(course_id, uploader_id);

CREATE TABLE assignments (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    course_id BIGINT NOT NULL REFERENCES courses(id),
    teacher_id BIGINT NOT NULL,
    student_id BIGINT REFERENCES app_users(id),
    -- Zero identifies the whole class. Other audience IDs identify one student.
    audience BIGINT GENERATED ALWAYS AS (COALESCE(student_id, 0)) STORED,
    CHECK (student_id IS NULL OR student_id > 0),
    title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 200),
    instructions TEXT NOT NULL CHECK(length(instructions) BETWEEN 1 AND 20000),
    due_at TIMESTAMPTZ NOT NULL,
    resource_id BIGINT UNIQUE,
    creation_key TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(course_id, creation_key),
    UNIQUE(id, course_id, audience),
    FOREIGN KEY (course_id, teacher_id) REFERENCES courses(id, teacher_id),
    FOREIGN KEY (resource_id, course_id, teacher_id)
        REFERENCES assignment_files(id, course_id, resource_owner),
    FOREIGN KEY (course_id, student_id) REFERENCES enrollments(course_id, student_id)
);
CREATE INDEX assignment_deadline ON assignments(course_id, due_at, id);

ALTER TABLE assignment_files ADD FOREIGN KEY (assignment_id) REFERENCES assignments(id);

CREATE TABLE assignment_attempts (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    assignment_id BIGINT NOT NULL,
    course_id BIGINT NOT NULL,
    audience BIGINT NOT NULL,
    student_id BIGINT NOT NULL REFERENCES app_users(id),
    attempt INTEGER NOT NULL CHECK(attempt > 0),
    answer TEXT NOT NULL CHECK(length(answer) <= 20000),
    file_id BIGINT UNIQUE,
    submitted_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    feedback TEXT CHECK(length(feedback) BETWEEN 1 AND 4000),
    score INTEGER CHECK(score BETWEEN 0 AND 100),
    revision_requested BOOLEAN NOT NULL DEFAULT FALSE,
    reviewed_at TIMESTAMPTZ,
    UNIQUE(assignment_id, student_id, attempt),
    CHECK (audience = 0 OR audience = student_id),
    FOREIGN KEY (assignment_id, course_id, audience) REFERENCES assignments(id, course_id, audience),
    FOREIGN KEY (course_id, student_id) REFERENCES enrollments(course_id, student_id),
    FOREIGN KEY (file_id, course_id, student_id, assignment_id)
        REFERENCES assignment_files(id, course_id, uploader_id, assignment_id),
    CHECK (answer <> '' OR file_id IS NOT NULL),
    CHECK ((feedback IS NOT NULL AND reviewed_at IS NOT NULL)
        OR (feedback IS NULL AND reviewed_at IS NULL AND score IS NULL AND NOT revision_requested))
);
