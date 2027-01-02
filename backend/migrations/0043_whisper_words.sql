-- Optional original Groq recognition evidence. Never backfill by resending audio.
ALTER TABLE speaking_reviews ADD COLUMN whisper_words jsonb,
    ADD CONSTRAINT whisper_words_private CHECK (whisper_words IS NULL OR (
        released IS NULL AND draft_transcript IS NOT NULL AND speech_provider = 'Groq'
        AND (ai_mode = 'private' OR (ai_mode = 'request' AND allow_transcription))
        AND jsonb_typeof(whisper_words) = 'array'
        AND jsonb_array_length(whisper_words) BETWEEN 1 AND 10000
    ));

-- During a rolling deploy an older API can release a review or revoke consent
-- without naming whisper_words. Clear it before the privacy check runs.
CREATE FUNCTION clear_review_whisper_words() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    NEW.whisper_words := NULL;
    RETURN NEW;
END;
$$;

CREATE TRIGGER clear_review_whisper_words
    BEFORE UPDATE OF released, allow_transcription ON speaking_reviews
    FOR EACH ROW
    WHEN (NEW.whisper_words IS NOT NULL AND
          (NEW.released IS NOT NULL OR (OLD.allow_transcription AND NOT NEW.allow_transcription)))
    EXECUTE FUNCTION clear_review_whisper_words();
