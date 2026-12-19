CREATE TABLE teacher_profiles (
    user_id BIGINT PRIMARY KEY REFERENCES app_users (id) ON DELETE CASCADE,
    biography TEXT,
    teaching_experience_years INTEGER CHECK (teaching_experience_years >= 0),
    certifications TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE student_profiles (
    user_id BIGINT PRIMARY KEY REFERENCES app_users (id) ON DELETE CASCADE,
    learning_goals TEXT,
    target_band NUMERIC(2, 1) CHECK (target_band >= 0 AND target_band <= 9),
    current_band NUMERIC(2, 1) CHECK (current_band >= 0 AND current_band <= 9),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE curriculum_proposals (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    teacher_id BIGINT NOT NULL REFERENCES app_users (id) ON DELETE RESTRICT,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    duration_months INTEGER NOT NULL CHECK (duration_months > 0),
    proposal_data JSONB NOT NULL DEFAULT '{}'::jsonb,
    status TEXT NOT NULL DEFAULT 'submitted'
        CHECK (status IN ('draft', 'submitted', 'revision_requested', 'approved', 'rejected')),
    reviewed_by_user_id BIGINT REFERENCES app_users (id) ON DELETE SET NULL,
    review_notes TEXT,
    submitted_at TIMESTAMPTZ,
    reviewed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE curricula (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    source_proposal_id BIGINT UNIQUE REFERENCES curriculum_proposals (id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    duration_months INTEGER NOT NULL CHECK (duration_months > 0),
    status TEXT NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'published', 'archived')),
    created_by_user_id BIGINT NOT NULL REFERENCES app_users (id) ON DELETE RESTRICT,
    approved_by_user_id BIGINT REFERENCES app_users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE courses (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    curriculum_id BIGINT REFERENCES curricula (id) ON DELETE SET NULL,
    teacher_id BIGINT NOT NULL REFERENCES app_users (id) ON DELETE RESTRICT,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    target_band NUMERIC(2, 1) CHECK (target_band >= 0 AND target_band <= 9),
    duration_months INTEGER CHECK (duration_months > 0),
    status TEXT NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'active', 'completed', 'archived')),
    start_date DATE,
    end_date DATE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (end_date IS NULL OR start_date IS NULL OR end_date >= start_date)
);

CREATE TABLE lessons (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    course_id BIGINT NOT NULL REFERENCES courses (id) ON DELETE CASCADE,
    lesson_number INTEGER NOT NULL CHECK (lesson_number > 0),
    title TEXT NOT NULL,
    objectives TEXT NOT NULL DEFAULT '',
    content JSONB NOT NULL DEFAULT '{}'::jsonb,
    status TEXT NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'published', 'archived')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (course_id, lesson_number)
);

CREATE TABLE enrollments (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    course_id BIGINT NOT NULL REFERENCES courses (id) ON DELETE CASCADE,
    student_id BIGINT NOT NULL REFERENCES app_users (id) ON DELETE RESTRICT,
    status TEXT NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'paused', 'completed', 'cancelled')),
    enrolled_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ,
    UNIQUE (course_id, student_id)
);

CREATE INDEX curriculum_proposals_teacher_idx ON curriculum_proposals (teacher_id);
CREATE INDEX curriculum_proposals_status_idx ON curriculum_proposals (status);
CREATE INDEX curricula_status_idx ON curricula (status);
CREATE INDEX courses_teacher_idx ON courses (teacher_id);
CREATE INDEX courses_status_idx ON courses (status);
CREATE INDEX lessons_course_idx ON lessons (course_id);
CREATE INDEX enrollments_student_idx ON enrollments (student_id);
CREATE INDEX enrollments_course_idx ON enrollments (course_id);

