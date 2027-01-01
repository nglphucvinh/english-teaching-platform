-- Keep the upload choice stable for idempotent submissions and worker retries.
-- The editable style and its private undo step live in versioned draft content.
ALTER TABLE speaking_reviews
    ADD COLUMN initial_simple_english BOOLEAN NOT NULL DEFAULT FALSE,
    ADD CONSTRAINT simple_english_groq_only CHECK
        (NOT initial_simple_english OR speech_provider = 'Groq');
