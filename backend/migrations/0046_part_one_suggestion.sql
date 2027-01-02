-- Private, validated Groq response pending application to a specific draft.
-- The same checkpoint that applies it also removes it. Never part of content.
ALTER TABLE speaking_reviews ADD COLUMN auto_suggestion JSONB;
