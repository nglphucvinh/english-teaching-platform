-- Keep all sections on the same snapshot. Only the owner sees the whole roster.
-- Project fields explicitly so private answers and marking keys never reach a report.
SELECT jsonb_build_object(
    'student_id', u.id,
    'name', CASE WHEN $2 THEN u.display_name || ' · ' || u.email ELSE u.display_name END,
    'current_band', CASE WHEN NOT $2 THEN p.current_band::text END,
    'target_band', CASE WHEN NOT $2 THEN p.target_band::text END,
    'course_target', c.target_band::text,
    'lessons', COALESCE((
        SELECT jsonb_agg(jsonb_build_object(
            'id', l.id, 'title', l.title, 'completed', COALESCE(lp.completed, false),
            'version', COALESCE(lp.version, 0),
            'vocabulary', CASE WHEN NOT $2 THEN COALESCE(lp.vocabulary, '') END
        ) ORDER BY l.lesson_number)
        FROM lessons l LEFT JOIN lesson_progress lp ON lp.lesson_id=l.id AND lp.student_id=u.id
        WHERE l.course_id=c.id AND l.status='published'
    ), '[]'),
    'attendance', COALESCE((
        SELECT jsonb_agg(jsonb_build_object(
            'event', e.id, 'title', s.title, 'starts_at', extract(epoch FROM e.starts_at)::bigint,
            'status', a.status
        ) ORDER BY e.starts_at DESC, e.id DESC)
        FROM attendance a JOIN calendar_events e ON e.id=a.event_id
        JOIN calendar_schedules s ON s.id=e.schedule_id AND s.course_id=a.course_id
        WHERE a.course_id=c.id AND a.student_id=u.id AND (s.student_id IS NULL OR s.student_id=u.id)
    ), '[]'),
    'homework', COALESCE((
        SELECT jsonb_agg(jsonb_build_object(
            'title', a.title, 'submitted', t.id IS NOT NULL, 'overdue', a.due_at < NOW()
                AND (t.id IS NULL OR t.revision_requested),
            'revision', COALESCE(t.revision_requested,false), 'score', t.score, 'feedback', t.feedback
        ) ORDER BY a.due_at DESC, a.id DESC)
        FROM assignments a LEFT JOIN LATERAL (
            SELECT id, revision_requested, score, feedback FROM assignment_attempts
            WHERE assignment_id=a.id AND student_id=u.id ORDER BY attempt DESC LIMIT 1
        ) t ON true
        WHERE a.course_id=c.id AND (a.student_id IS NULL OR a.student_id=u.id)
    ), '[]'),
    'assessments', COALESCE((
        SELECT jsonb_agg(jsonb_build_object(
            'id', a.id, 'title', a.paper->>'title', 'submitted', t.id IS NOT NULL,
            'score', t.score, 'maximum', a.max_points, 'feedback', t.feedback, 'band', t.band::text,
            'questions', CASE WHEN t.score IS NULL THEN '[]'::jsonb ELSE (
                SELECT jsonb_agg(jsonb_build_object(
                    'skill', q.item->>'skill', 'points', (q.item->>'points')::int,
                    'mark', t.marks->(q.n::int-1), 'objective', q.item->>'format'<>'manual'
                ) ORDER BY q.n)
                FROM jsonb_array_elements(a.paper->'questions') WITH ORDINALITY AS q(item,n)
            ) END
        ) ORDER BY t.submitted_at DESC NULLS LAST, a.id DESC)
        FROM assessments a LEFT JOIN assessment_submissions t ON t.assessment_id=a.id AND t.student_id=u.id
        WHERE a.course_id=c.id AND a.published_at IS NOT NULL
    ), '[]')
)
FROM courses c JOIN enrollments r ON r.course_id=c.id
JOIN app_users u ON u.id=r.student_id
LEFT JOIN student_profiles p ON p.user_id=u.id
WHERE c.id=$1 AND r.status='active' AND u.role='student' AND u.is_active AND ($2 OR u.id=$3)
ORDER BY u.display_name, u.id
