-- Folders are private labels, independent of course enrollments and draft versions.
CREATE TABLE speaking_review_folders (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    teacher_id BIGINT NOT NULL REFERENCES app_users(id),
    name TEXT NOT NULL CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 60
        AND lower(name) NOT IN ('all reviews', 'ungrouped') AND name !~ '[[:cntrl:]]'),
    revision BIGINT NOT NULL DEFAULT 0,
    UNIQUE (id, teacher_id)
);
CREATE UNIQUE INDEX speaking_folder_names ON speaking_review_folders(teacher_id, lower(name));

ALTER TABLE speaking_reviews
    -- Synchronous Tools checks do not publish background jobs or Inbox alerts.
    ADD COLUMN az_sync_until TIMESTAMPTZ,
    ADD COLUMN folder_id BIGINT,
    ADD COLUMN folder_version BIGINT NOT NULL DEFAULT 0,
    ADD CHECK (folder_id IS NULL OR course_id IS NULL),
    ADD FOREIGN KEY (folder_id, teacher_id) REFERENCES speaking_review_folders(id, teacher_id);
CREATE INDEX private_speaking_folder_members ON speaking_reviews(folder_id, file_id)
    WHERE folder_id IS NOT NULL;

-- Keep confirmations independent of any search, filter or client-side selection.
-- Compare the exact membership and saved revisions again under the review locks.
CREATE VIEW speaking_folder_status AS
SELECT f.id, f.teacher_id, f.name, f.revision, count(r.file_id) AS total,
    coalesce(bool_or(
        (r.ai_status='working' AND r.draft_started_at >= now()-interval '4 minutes')
        OR r.az_sync_until > now() OR j.state='working' OR clips.generating
    ), false) AS busy,
    encode(sha256(convert_to(jsonb_build_array(f.id, f.revision,
        jsonb_agg(jsonb_build_array(r.file_id, r.folder_version, r.version,
            r.draft_generation, r.ai_status, r.az_tries, j.id, j.state, clips.revisions)
            ORDER BY r.file_id))::text, 'UTF8')), 'hex') AS stamp
FROM speaking_review_folders f
LEFT JOIN speaking_reviews r ON r.folder_id=f.id
LEFT JOIN pronunciation_job_status j ON j.file_id=r.file_id
LEFT JOIN LATERAL (
    SELECT bool_or(p.generating_until > now()) AS generating,
           jsonb_agg(jsonb_build_array(p.start_ms,p.end_ms,p.revision)
                     ORDER BY p.start_ms,p.end_ms) AS revisions
    FROM pronunciation_results p WHERE p.file_id=r.file_id
) clips ON true
GROUP BY f.id;
