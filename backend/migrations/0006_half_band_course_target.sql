ALTER TABLE courses
    ADD CONSTRAINT courses_target_band_half_step
    CHECK (target_band IS NULL OR target_band * 2 = TRUNC(target_band * 2));
