-- Attendance belongs to a single occurrence, including in a recurring series.
CREATE TABLE attendance (
    event_id BIGINT NOT NULL REFERENCES calendar_events(id),
    course_id BIGINT NOT NULL,
    student_id BIGINT NOT NULL,
    status TEXT NOT NULL CHECK (status IN (
        'present', 'late', 'absent', 'excused', 'cancelled_by_teacher', 'cancelled_by_student'
    )),
    recorded_by BIGINT NOT NULL REFERENCES app_users(id),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (event_id, student_id),
    FOREIGN KEY (course_id, student_id) REFERENCES enrollments(course_id, student_id)
);
CREATE INDEX attendance_course_student ON attendance(course_id, student_id);

ALTER TABLE lessons ADD UNIQUE(id, course_id);
CREATE TABLE lesson_progress (
    lesson_id BIGINT NOT NULL,
    course_id BIGINT NOT NULL,
    student_id BIGINT NOT NULL,
    completed BOOLEAN NOT NULL,
    vocabulary TEXT NOT NULL CHECK (length(vocabulary) <= 2000),
    version BIGINT NOT NULL DEFAULT 1 CHECK (version > 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (lesson_id, student_id),
    FOREIGN KEY (lesson_id, course_id) REFERENCES lessons(id, course_id),
    FOREIGN KEY (course_id, student_id) REFERENCES enrollments(course_id, student_id)
);
