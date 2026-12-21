CREATE TABLE course_messages (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    course_id BIGINT NOT NULL REFERENCES courses(id),
    sender_id BIGINT NOT NULL REFERENCES app_users(id),
    creation_key TEXT NOT NULL,
    thread TEXT NOT NULL CHECK (length(thread) BETWEEN 1 AND 80),
    body TEXT NOT NULL CHECK (length(body) BETWEEN 1 AND 4000),
    sent_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    hidden_at TIMESTAMPTZ,
    UNIQUE(sender_id, creation_key)
);
CREATE INDEX message_history ON course_messages(course_id,thread,id DESC);

CREATE TABLE message_blocks (
    course_id BIGINT NOT NULL REFERENCES courses(id),
    owner_id BIGINT NOT NULL REFERENCES app_users(id),
    blocked_id BIGINT NOT NULL REFERENCES app_users(id),
    PRIMARY KEY (course_id,owner_id,blocked_id),
    CHECK (owner_id<>blocked_id)
);

CREATE TABLE message_reports (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    message_id BIGINT NOT NULL REFERENCES course_messages(id),
    reporter_id BIGINT NOT NULL REFERENCES app_users(id),
    reason TEXT NOT NULL CHECK (length(reason) BETWEEN 1 AND 1000),
    reported_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    resolved_by BIGINT REFERENCES app_users(id),
    resolved_at TIMESTAMPTZ,
    outcome TEXT CHECK (outcome IN ('hide','dismiss')),
    UNIQUE(message_id,reporter_id)
);
CREATE INDEX pending_reports ON message_reports(id) WHERE resolved_at IS NULL;

CREATE TABLE inbox_preferences (
    user_id BIGINT PRIMARY KEY REFERENCES app_users(id),
    messages BOOLEAN NOT NULL,
    activity BOOLEAN NOT NULL
);
CREATE TABLE inbox_reads (
    user_id BIGINT NOT NULL REFERENCES app_users(id),
    item TEXT NOT NULL,
    read_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(user_id,item)
);

-- Derive access on every request. No stale recipient list survives revocation.
CREATE VIEW communication_members AS
SELECT c.id AS course_id,c.title,c.teacher_id,c.status,c.teacher_id AS viewer,
       true AS teacher,c.created_at AS joined
FROM courses c JOIN app_users u ON u.id=c.teacher_id
WHERE c.status IN ('active','completed') AND u.is_active AND u.role='teacher'
UNION ALL
SELECT c.id,c.title,c.teacher_id,c.status,e.student_id,false,e.enrolled_at
FROM courses c JOIN enrollments e ON e.course_id=c.id JOIN app_users u ON u.id=e.student_id
WHERE c.status IN ('active','completed') AND e.status='active' AND u.is_active AND u.role='student';

-- The same opaque thread identifier is used by both participants. The student
-- never sees the teacher's contact list or another student's assignment thread.
CREATE VIEW private_contacts AS
SELECT m.course_id,m.viewer,m.teacher,e.student_id,
       CASE WHEN m.teacher THEN s.id ELSE t.id END AS peer,
       CASE WHEN m.teacher THEN s.display_name || ' · ' || s.email ELSE t.display_name END AS name
FROM communication_members m
JOIN enrollments e ON e.course_id=m.course_id AND (m.teacher OR e.student_id=m.viewer)
JOIN app_users s ON s.id=e.student_id JOIN app_users t ON t.id=m.teacher_id
WHERE e.status='active' AND s.is_active AND s.role='student' AND t.is_active AND t.role='teacher';

CREATE VIEW communication_threads AS
SELECT course_id,viewer,'announcements'::text AS thread,'Class announcements'::text AS label,
       NULL::bigint AS peer, teacher AS can_post
FROM communication_members
UNION ALL
SELECT course_id,viewer,'direct-' || student_id,'Private · ' || name,peer,true FROM private_contacts
UNION ALL
SELECT m.course_id,m.viewer,'lesson-' || l.id,'Class discussion · ' || l.title,NULL,true
FROM communication_members m JOIN lessons l ON l.course_id=m.course_id AND l.status='published'
UNION ALL
SELECT p.course_id,p.viewer,'task-' || a.id || '-' || p.student_id,
       'Assignment · ' || a.title || ' · ' || p.name,p.peer,true
FROM private_contacts p JOIN assignments a ON a.course_id=p.course_id
WHERE a.student_id IS NULL OR a.student_id=p.student_id;

CREATE VIEW blocked_pairs AS
SELECT course_id,owner_id AS viewer,blocked_id AS peer FROM message_blocks
UNION ALL
SELECT course_id,blocked_id,owner_id FROM message_blocks;

CREATE VIEW visible_messages AS
SELECT t.viewer,t.label,m.id,m.course_id,m.thread,m.sender_id,m.body,m.sent_at,
       u.display_name AS author
FROM communication_threads t JOIN course_messages m ON m.course_id=t.course_id AND m.thread=t.thread
JOIN app_users u ON u.id=m.sender_id
WHERE m.hidden_at IS NULL AND NOT EXISTS (
    SELECT 1 FROM blocked_pairs b
    WHERE b.course_id=m.course_id AND b.viewer=t.viewer AND b.peer=m.sender_id
);

-- These notifications reflect current records. A submitted correction removes
-- its reminder, and rescheduling replaces the old calendar reminder.
CREATE VIEW inbox_activity AS
SELECT m.viewer,m.course_id,'assignment-' || a.id AS item,'New assignment · ' || a.title AS label,a.created_at AS occurred
FROM communication_members m JOIN assignments a ON a.course_id=m.course_id
WHERE NOT m.teacher AND (a.student_id IS NULL OR a.student_id=m.viewer) AND a.created_at>=m.joined
UNION ALL
SELECT m.viewer,m.course_id,'due-' || a.id || '-' || COALESCE(t.attempt,0),
       'Due within 24 hours · ' || a.title,a.due_at - INTERVAL '24 hours'
FROM communication_members m JOIN assignments a ON a.course_id=m.course_id
LEFT JOIN LATERAL (
    SELECT attempt,revision_requested FROM assignment_attempts
    WHERE assignment_id=a.id AND student_id=m.viewer ORDER BY attempt DESC LIMIT 1
) t ON true
WHERE NOT m.teacher AND (a.student_id IS NULL OR a.student_id=m.viewer)
  AND m.status='active' AND a.due_at>NOW() AND a.due_at<=NOW()+INTERVAL '24 hours'
  AND (t.attempt IS NULL OR t.revision_requested)
UNION ALL
SELECT m.viewer,m.course_id,'attempt-' || t.id,'Submission received · ' || a.title,t.submitted_at
FROM communication_members m JOIN assignments a ON a.course_id=m.course_id
JOIN assignment_attempts t ON t.assignment_id=a.id
WHERE m.teacher
UNION ALL
SELECT m.viewer,m.course_id,'feedback-' || t.id,
       CASE WHEN t.revision_requested THEN 'Correction requested · ' ELSE 'Feedback returned · ' END || a.title,t.reviewed_at
FROM communication_members m JOIN assignments a ON a.course_id=m.course_id
JOIN assignment_attempts t ON t.assignment_id=a.id AND t.student_id=m.viewer
WHERE NOT m.teacher AND t.reviewed_at IS NOT NULL
UNION ALL
SELECT m.viewer,m.course_id,'assessment-' || a.id,'New assessment · ' || (a.paper->>'title'),a.published_at
FROM communication_members m JOIN assessments a ON a.course_id=m.course_id
WHERE NOT m.teacher AND a.published_at>=m.joined
UNION ALL
SELECT m.viewer,m.course_id,'grade-' || s.id,'Grade returned · ' || (a.paper->>'title'),s.graded_at
FROM communication_members m JOIN assessments a ON a.course_id=m.course_id
JOIN assessment_submissions s ON s.assessment_id=a.id AND s.student_id=m.viewer
WHERE NOT m.teacher AND s.graded_at IS NOT NULL
UNION ALL
SELECT m.viewer,m.course_id,'reminder-' || e.id || '-' || e.version,
       'Starting soon · ' || s.title,e.starts_at-s.reminder_minutes*INTERVAL '1 minute'
FROM communication_members m JOIN calendar_schedules s ON s.course_id=m.course_id
JOIN calendar_events e ON e.schedule_id=s.id
WHERE m.status='active' AND (m.teacher OR s.student_id IS NULL OR s.student_id=m.viewer)
  AND e.status IN ('scheduled','rescheduled') AND e.starts_at>NOW()
  AND e.starts_at<=NOW()+s.reminder_minutes*INTERVAL '1 minute'
UNION ALL
SELECT m.viewer,m.course_id,'change-' || e.id || '-' || e.version,
       CASE WHEN e.status='cancelled' THEN 'Cancelled · ' ELSE 'Rescheduled · ' END || s.title,e.updated_at
FROM communication_members m JOIN calendar_schedules s ON s.course_id=m.course_id
JOIN calendar_events e ON e.schedule_id=s.id
WHERE (m.teacher OR s.student_id IS NULL OR s.student_id=m.viewer)
  AND e.updated_by<>m.viewer AND e.status IN ('cancelled','rescheduled') AND e.updated_at>=m.joined;

CREATE VIEW inbox_items AS
SELECT v.viewer,v.course_id,'message-' || v.id AS item,
       v.author || ' · ' || v.label AS label,v.sent_at AS occurred,v.thread
FROM visible_messages v LEFT JOIN inbox_preferences p ON p.user_id=v.viewer
WHERE v.viewer<>v.sender_id AND COALESCE(p.messages,true)
UNION ALL
SELECT a.viewer,a.course_id,a.item,a.label,a.occurred,NULL
FROM inbox_activity a LEFT JOIN inbox_preferences p ON p.user_id=a.viewer
WHERE a.occurred>=NOW()-INTERVAL '30 days' AND COALESCE(p.activity,true);
