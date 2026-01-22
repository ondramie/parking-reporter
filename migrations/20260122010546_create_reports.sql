CREATE TYPE report_status AS ENUM ('pending', 'calling', 'completed', 'failed');

CREATE TABLE reports (
    id UUID PRIMARY KEY,
    license_plate VARCHAR(20) NOT NULL,
    location TEXT NOT NULL,
    description TEXT,
    photo_url TEXT,
    status report_status NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_reports_status ON reports(status);
CREATE INDEX idx_reports_created_at ON reports(created_at DESC);
