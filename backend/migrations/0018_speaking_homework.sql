ALTER TABLE assignments ADD COLUMN speaking BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE assignment_attempts
    ADD COLUMN allow_transcription BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN draft_started_at TIMESTAMPTZ,
    ADD COLUMN draft_generation BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN draft_transcript TEXT,
    ADD COLUMN transcript TEXT,
    ADD CHECK (NOT allow_transcription OR file_id IS NOT NULL),
    ADD CHECK (draft_started_at IS NULL OR (allow_transcription AND reviewed_at IS NULL AND draft_transcript IS NULL)),
    ADD CHECK (draft_transcript IS NULL OR (allow_transcription AND reviewed_at IS NULL
        AND length(draft_transcript) BETWEEN 1 AND 50000)),
    ADD CHECK (transcript IS NULL OR (file_id IS NOT NULL AND reviewed_at IS NOT NULL
        AND length(transcript) BETWEEN 1 AND 50000));
