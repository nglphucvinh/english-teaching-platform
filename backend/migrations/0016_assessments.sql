-- A paper contains the ordered prompts, rubrics and private marking key.
-- Publication freezes it so later grading always uses the same rules.
CREATE TABLE assessments (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    course_id BIGINT NOT NULL REFERENCES courses(id),
    teacher_id BIGINT NOT NULL,
    creation_key TEXT NOT NULL,
    paper JSONB NOT NULL,
    max_points INTEGER NOT NULL CHECK (max_points BETWEEN 1 AND 10000),
    version BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    published_at TIMESTAMPTZ,
    UNIQUE(course_id, creation_key),
    UNIQUE(id, course_id),
    FOREIGN KEY (course_id, teacher_id) REFERENCES courses(id, teacher_id),
    CHECK (paper->>'kind' IN ('quiz','exam','mock_exam','mid_course','final')),
    CHECK (jsonb_array_length(paper->'questions') BETWEEN 1 AND 100)
);

CREATE TABLE assessment_submissions (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    assessment_id BIGINT NOT NULL,
    course_id BIGINT NOT NULL,
    student_id BIGINT NOT NULL,
    answers JSONB NOT NULL,
    marks JSONB NOT NULL,
    score INTEGER CHECK (score BETWEEN 0 AND 10000),
    submitted_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    feedback TEXT CHECK (length(feedback) BETWEEN 1 AND 4000),
    band NUMERIC(2,1) CHECK (band BETWEEN 0 AND 9 AND mod(band,0.5)=0),
    graded_by BIGINT REFERENCES app_users(id),
    graded_at TIMESTAMPTZ,
    UNIQUE(assessment_id, student_id),
    FOREIGN KEY (assessment_id, course_id) REFERENCES assessments(id, course_id),
    FOREIGN KEY (course_id, student_id) REFERENCES enrollments(course_id, student_id),
    CHECK (jsonb_array_length(answers)=jsonb_array_length(marks)),
    CHECK ((graded_at IS NULL AND graded_by IS NULL AND feedback IS NULL AND band IS NULL)
        OR (graded_at IS NOT NULL AND graded_by IS NOT NULL AND feedback IS NOT NULL AND score IS NOT NULL))
);
CREATE INDEX assessment_history ON assessment_submissions(course_id,student_id,submitted_at DESC);
