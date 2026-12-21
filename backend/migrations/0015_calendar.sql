-- One immutable schedule per creation request. A one-off has one occurrence.
CREATE TABLE calendar_schedules (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    course_id BIGINT NOT NULL REFERENCES courses(id),
    student_id BIGINT REFERENCES app_users(id),
    created_by BIGINT NOT NULL REFERENCES app_users(id),
    creation_key TEXT NOT NULL,
    title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    kind TEXT NOT NULL CHECK (kind IN
        ('lesson','exam','mock_exam','homework','activity','availability','break')),
    location TEXT NOT NULL CHECK (length(location) <= 300),
    notes TEXT NOT NULL CHECK (length(notes) <= 4000),
    meet_url TEXT CHECK (meet_url IS NULL OR
        (kind='lesson' AND student_id IS NOT NULL AND
         meet_url ~ '^https://meet[.]google[.]com/[a-z]{3}-[a-z]{4}-[a-z]{3}$')),
    reminder_minutes INTEGER CHECK (reminder_minutes BETWEEN 1 AND 10080),
    time_zone TEXT NOT NULL,
    first_start TIMESTAMPTZ NOT NULL,
    duration_minutes INTEGER NOT NULL CHECK (duration_minutes BETWEEN 1 AND 1440),
    occurrences INTEGER NOT NULL CHECK (occurrences BETWEEN 1 AND 104),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(created_by, creation_key),
    FOREIGN KEY (course_id, student_id) REFERENCES enrollments(course_id, student_id),
    CHECK (occurrences=1 OR kind='lesson')
);
CREATE INDEX calendar_course ON calendar_schedules(course_id, student_id);

CREATE TABLE calendar_events (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    schedule_id BIGINT NOT NULL REFERENCES calendar_schedules(id),
    occurrence INTEGER NOT NULL CHECK (occurrence BETWEEN 1 AND 104),
    starts_at TIMESTAMPTZ NOT NULL,
    ends_at TIMESTAMPTZ NOT NULL,
    status TEXT NOT NULL DEFAULT 'scheduled'
        CHECK (status IN ('scheduled','rescheduled','cancelled','completed')),
    version BIGINT NOT NULL DEFAULT 0,
    updated_by BIGINT NOT NULL REFERENCES app_users(id),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(schedule_id, occurrence),
    CHECK (ends_at > starts_at AND ends_at <= starts_at + INTERVAL '24 hours')
);
CREATE INDEX calendar_start ON calendar_events(starts_at);
