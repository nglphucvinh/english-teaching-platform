-- Optional original Groq recognition evidence. Never backfill by resending audio.
ALTER TABLE speaking_reviews ADD COLUMN whisper_words jsonb,
    ADD CONSTRAINT whisper_words_private CHECK (whisper_words IS NULL OR (
        released IS NULL AND draft_transcript IS NOT NULL AND speech_provider = 'Groq'
        AND (ai_mode = 'private' OR (ai_mode = 'request' AND allow_transcription))
        AND jsonb_typeof(whisper_words) = 'array'
        AND jsonb_array_length(whisper_words) BETWEEN 1 AND 10000
    ));
