-- New checks use the platform agreement. Keep attempt counts, budget and
-- selected intervals, but retire the per-clip request and approval state.
ALTER TABLE speaking_reviews
    DROP CONSTRAINT pronunciation_clip,
    DROP COLUMN az_granted,
    DROP COLUMN az_version,
    ADD CONSTRAINT pronunciation_clip CHECK (
        (az_start_ms IS NULL AND az_end_ms IS NULL AND az_enrollment IS NULL)
        OR (az_start_ms IS NOT NULL AND az_end_ms IS NOT NULL AND az_enrollment IS NOT NULL
            AND az_start_ms >= 0 AND az_end_ms <= 86400000
            AND az_end_ms - az_start_ms BETWEEN 1000 AND 180000 AND released IS NULL)
    );
