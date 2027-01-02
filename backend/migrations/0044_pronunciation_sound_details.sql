-- Older API replicas strictly decode evidence.cues. Keep that JSON unchanged.
-- One list per occurrence, including empty lists, in the same immutable order.
ALTER TABLE pronunciation_results
    ADD COLUMN sound_details jsonb,
    ADD CONSTRAINT sound_details_match_cues CHECK (sound_details IS NULL OR (
        jsonb_typeof(sound_details) = 'array'
        AND evidence ? 'cues'
        AND jsonb_array_length(sound_details) = jsonb_array_length(evidence->'cues')
    ));
