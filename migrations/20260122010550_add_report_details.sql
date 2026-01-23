ALTER TABLE reports
    ADD COLUMN vehicle_color VARCHAR(50),
    ADD COLUMN vehicle_make VARCHAR(50),
    ADD COLUMN vehicle_model VARCHAR(50),
    ADD COLUMN cross_street VARCHAR(255),
    ADD COLUMN violation_type VARCHAR(100),
    ADD COLUMN observed_at TIMESTAMPTZ;
