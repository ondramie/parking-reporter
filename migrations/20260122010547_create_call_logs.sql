CREATE TYPE call_status AS ENUM ('initiated', 'ringing', 'in_progress', 'completed', 'failed', 'no_answer', 'busy');

CREATE TABLE call_logs (
    id UUID PRIMARY KEY,
    report_id UUID NOT NULL REFERENCES reports(id) ON DELETE CASCADE,
    twilio_call_sid VARCHAR(64),
    status call_status NOT NULL DEFAULT 'initiated',
    duration_seconds INTEGER,
    transcript TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_call_logs_report_id ON call_logs(report_id);
CREATE INDEX idx_call_logs_twilio_call_sid ON call_logs(twilio_call_sid);
CREATE INDEX idx_call_logs_created_at ON call_logs(created_at DESC);
