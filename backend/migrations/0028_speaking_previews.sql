-- Existing reviews and their transcription-only permissions never opt into feedback.
ALTER TABLE speaking_reviews
    ADD COLUMN ai_mode TEXT NOT NULL DEFAULT 'manual'
        CHECK (ai_mode IN ('manual','private','request')),
    ADD COLUMN ai_status TEXT NOT NULL DEFAULT 'none'
        CHECK (ai_status IN ('none','waiting','working','failed','ready','cancelled')),
    ADD COLUMN ai_tries INTEGER NOT NULL DEFAULT 0 CHECK (ai_tries BETWEEN 0 AND 3),
    ADD COLUMN ai_authorized_at TIMESTAMPTZ,
    ADD CONSTRAINT speaking_preview_permission CHECK (
        (ai_mode='manual' AND ai_status='none' AND ai_authorized_at IS NULL)
        OR (ai_mode='request' AND permission_requested AND ai_status<>'none')
        OR (ai_mode='private' AND NOT permission_requested AND ai_authorized_at IS NOT NULL AND ai_status<>'none')
    );
