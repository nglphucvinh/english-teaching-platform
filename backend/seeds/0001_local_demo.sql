-- Optional local demo data. Apply after migrations with:
-- psql "$DATABASE_URL" -f backend/seeds/0001_local_demo.sql
-- Password for both accounts: password123
-- Argon2 hash generated for this local-only seed; never use these credentials in production.
INSERT INTO app_users (email, display_name, role, password_hash)
VALUES
    ('step4.teacher@example.com', 'Demo Teacher', 'teacher', '$argon2id$v=19$m=19456,t=2,p=1$ZGVtb3NhbHQ$uN1XbDH5k1bNXJ4kZP6dRvfzGv04COn8xyvjz7ljI3A'),
    ('step3.student@example.com', 'Demo Student', 'student', '$argon2id$v=19$m=19456,t=2,p=1$ZGVtb3NhbHQ$uN1XbDH5k1bNXJ4kZP6dRvfzGv04COn8xyvjz7ljI3A')
ON CONFLICT (email) DO NOTHING;

INSERT INTO teacher_profiles (user_id, biography)
SELECT id, 'Local demo IELTS tutor.' FROM app_users
WHERE email = 'step4.teacher@example.com'
ON CONFLICT (user_id) DO NOTHING;

INSERT INTO student_profiles (user_id, learning_goals, target_band)
SELECT id, 'Improve IELTS skills through structured practice.', 7.0 FROM app_users
WHERE email = 'step3.student@example.com'
ON CONFLICT (user_id) DO NOTHING;

INSERT INTO courses (teacher_id, title, description, target_band, duration_months, status)
SELECT id, 'IELTS Foundations', 'A sample course for local development.', 7.0, 3, 'active'
FROM app_users WHERE email = 'step4.teacher@example.com'
AND NOT EXISTS (SELECT 1 FROM courses WHERE title = 'IELTS Foundations' AND teacher_id = app_users.id);

INSERT INTO lessons (course_id, lesson_number, title, objectives, status)
SELECT id, 1, 'Understanding the IELTS Format', 'Identify the four test sections and their timing.', 'published'
FROM courses WHERE title = 'IELTS Foundations'
ON CONFLICT (course_id, lesson_number) DO NOTHING;

INSERT INTO enrollments (course_id, student_id, status)
SELECT c.id, u.id, 'active' FROM courses c
JOIN app_users u ON u.email = 'step3.student@example.com'
WHERE c.title = 'IELTS Foundations'
ON CONFLICT (course_id, student_id) DO NOTHING;
