-- Previously, all requests and opt-ins named OpenAI. Keep these grants scoped
-- to their original provider, including rows written by an older API replica.
ALTER TABLE speaking_reviews ADD COLUMN speech_provider TEXT NOT NULL DEFAULT 'OpenAI'
    CHECK (speech_provider IN ('OpenAI', 'Groq'));
ALTER TABLE assignment_attempts ADD COLUMN speech_provider TEXT NOT NULL DEFAULT 'OpenAI'
    CHECK (speech_provider IN ('OpenAI', 'Groq'));
