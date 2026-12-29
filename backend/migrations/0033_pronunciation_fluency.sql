-- Older assessments retain their pronunciation note. Reopening one never
-- triggers another provider call or invents missing fluency evidence.
ALTER TABLE pronunciation_results
    ADD COLUMN fluency_suggestion TEXT CHECK (char_length(fluency_suggestion) BETWEEN 1 AND 1000);
