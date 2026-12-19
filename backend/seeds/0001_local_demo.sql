-- Local-only demo records. Use psql's stop-on-error mode:
-- psql -v ON_ERROR_STOP=1 "$DATABASE_URL" -f backend/seeds/0001_local_demo.sql
-- Both accounts use password123; run only against a local development database.
BEGIN;

DO $$
BEGIN
    IF current_database() NOT IN ('english_platform', 'english_platform_test')
       OR current_database() = 'template1' THEN
        RAISE EXCEPTION 'local demo seed is restricted to named local development databases';
    END IF;
END;
$$;

-- Serialize seed runs and fail clearly if the reserved demo emails belong to other accounts.
SELECT pg_advisory_xact_lock(hashtext('english-platform-local-demo-seed'));
DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM app_users
        WHERE (email = 'step4.teacher@example.com' AND role <> 'teacher')
           OR (email = 'step3.student@example.com' AND role <> 'student')
    ) THEN
        RAISE EXCEPTION 'a reserved demo email already exists with a conflicting role';
    END IF;
END;
$$;

INSERT INTO app_users (email, display_name, role, password_hash)
VALUES
    ('step4.teacher@example.com', 'Demo Teacher', 'teacher', '$argon2id$v=19$m=19456,t=2,p=1$ZGVtb3NhbHQ$uN1XbDH5k1bNXJ4kZP6dRvfzGv04COn8xyvjz7ljI3A'),
    ('step3.student@example.com', 'Demo Student', 'student', '$argon2id$v=19$m=19456,t=2,p=1$ZGVtb3NhbHQ$uN1XbDH5k1bNXJ4kZP6dRvfzGv04COn8xyvjz7ljI3A')
ON CONFLICT (email) DO NOTHING;

INSERT INTO teacher_profiles (user_id, biography)
SELECT id, 'Local demo IELTS tutor.' FROM app_users
WHERE email = 'step4.teacher@example.com' AND role = 'teacher'
ON CONFLICT (user_id) DO NOTHING;

INSERT INTO student_profiles (user_id, learning_goals, target_band)
SELECT id, 'Improve IELTS skills through structured practice.', 7.0 FROM app_users
WHERE email = 'step3.student@example.com' AND role = 'student'
ON CONFLICT (user_id) DO NOTHING;

INSERT INTO courses (teacher_id, title, description, target_band, duration_months, status)
SELECT id, 'IELTS Foundations — Local Demo', 'Seeded local demo course.', 7.0, 3, 'active'
FROM app_users WHERE email = 'step4.teacher@example.com' AND role = 'teacher'
AND NOT EXISTS (
    SELECT 1 FROM courses c
    WHERE c.teacher_id = app_users.id
      AND c.title = 'IELTS Foundations — Local Demo'
      AND c.description = 'Seeded local demo course.'
)
ON CONFLICT DO NOTHING;

INSERT INTO lessons (course_id, lesson_number, title, objectives, status)
SELECT c.id, 1, 'Understanding the IELTS Format', 'Identify the four test sections and their timing.', 'published'
FROM courses c JOIN app_users t ON t.id = c.teacher_id
WHERE t.email = 'step4.teacher@example.com'
  AND c.title = 'IELTS Foundations — Local Demo'
  AND c.description = 'Seeded local demo course.'
ON CONFLICT (course_id, lesson_number) DO NOTHING;

INSERT INTO enrollments (course_id, student_id, status)
SELECT c.id, s.id, 'active'
FROM courses c
JOIN app_users t ON t.id = c.teacher_id AND t.email = 'step4.teacher@example.com'
JOIN app_users s ON s.email = 'step3.student@example.com' AND s.role = 'student'
WHERE c.title = 'IELTS Foundations — Local Demo'
  AND c.description = 'Seeded local demo course.'
ON CONFLICT (course_id, student_id) DO NOTHING;

COMMIT;
