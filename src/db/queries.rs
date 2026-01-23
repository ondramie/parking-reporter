#![allow(dead_code)]

use sqlx::PgPool;
use uuid::Uuid;

use super::models::{CallLog, CallStatus, ConversationMessage, CreateReport, Report, ReportStatus};
use crate::error::AppError;

pub async fn create_report(pool: &PgPool, input: CreateReport) -> Result<Report, AppError> {
    let report = sqlx::query_as::<_, Report>(
        r#"
        INSERT INTO reports (id, license_plate, location, description, photo_url, vehicle_color, vehicle_make, vehicle_model, cross_street, violation_type, observed_at, status, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, NOW(), NOW())
        RETURNING *
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(&input.license_plate)
    .bind(&input.location)
    .bind(&input.description)
    .bind(&input.photo_url)
    .bind(&input.vehicle_color)
    .bind(&input.vehicle_make)
    .bind(&input.vehicle_model)
    .bind(&input.cross_street)
    .bind(&input.violation_type)
    .bind(input.observed_at)
    .bind(ReportStatus::Pending)
    .fetch_one(pool)
    .await?;
    Ok(report)
}

pub async fn get_report(pool: &PgPool, id: Uuid) -> Result<Report, AppError> {
    let report = sqlx::query_as::<_, Report>("SELECT * FROM reports WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Report {id} not found")))?;
    Ok(report)
}

pub async fn list_reports(pool: &PgPool, limit: i64) -> Result<Vec<Report>, AppError> {
    let reports =
        sqlx::query_as::<_, Report>("SELECT * FROM reports ORDER BY created_at DESC LIMIT $1")
            .bind(limit)
            .fetch_all(pool)
            .await?;
    Ok(reports)
}

pub async fn update_report_status(
    pool: &PgPool,
    id: Uuid,
    status: ReportStatus,
) -> Result<Report, AppError> {
    let report = sqlx::query_as::<_, Report>(
        r#"
        UPDATE reports SET status = $2, updated_at = NOW()
        WHERE id = $1
        RETURNING *
        "#,
    )
    .bind(id)
    .bind(status)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Report {id} not found")))?;
    Ok(report)
}

pub async fn create_call_log(pool: &PgPool, report_id: Uuid) -> Result<CallLog, AppError> {
    let call_log = sqlx::query_as::<_, CallLog>(
        r#"
        INSERT INTO call_logs (id, report_id, status, created_at, updated_at)
        VALUES ($1, $2, $3, NOW(), NOW())
        RETURNING *
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(report_id)
    .bind(CallStatus::Initiated)
    .fetch_one(pool)
    .await?;
    Ok(call_log)
}

pub async fn update_call_log(
    pool: &PgPool,
    id: Uuid,
    status: CallStatus,
    duration_seconds: Option<i32>,
    transcript: Option<String>,
) -> Result<CallLog, AppError> {
    let call_log = sqlx::query_as::<_, CallLog>(
        r#"
        UPDATE call_logs
        SET status = $2, duration_seconds = COALESCE($3, duration_seconds), transcript = COALESCE($4, transcript), updated_at = NOW()
        WHERE id = $1
        RETURNING *
        "#,
    )
    .bind(id)
    .bind(status)
    .bind(duration_seconds)
    .bind(transcript)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("CallLog {id} not found")))?;
    Ok(call_log)
}

pub async fn update_call_log_by_sid(
    pool: &PgPool,
    twilio_call_sid: &str,
    status: CallStatus,
    duration_seconds: Option<i32>,
) -> Result<CallLog, AppError> {
    let call_log = sqlx::query_as::<_, CallLog>(
        r#"
        UPDATE call_logs
        SET status = $2, duration_seconds = COALESCE($3, duration_seconds), updated_at = NOW()
        WHERE twilio_call_sid = $1
        RETURNING *
        "#,
    )
    .bind(twilio_call_sid)
    .bind(status)
    .bind(duration_seconds)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("CallLog with sid {twilio_call_sid} not found")))?;
    Ok(call_log)
}

pub async fn update_call_log_by_sid_with_transcript(
    pool: &PgPool,
    twilio_call_sid: &str,
    status: CallStatus,
    duration_seconds: Option<i32>,
    transcript: Option<String>,
) -> Result<CallLog, AppError> {
    let call_log = sqlx::query_as::<_, CallLog>(
        r#"
        UPDATE call_logs
        SET status = $2, duration_seconds = COALESCE($3, duration_seconds), transcript = COALESCE($4, transcript), updated_at = NOW()
        WHERE twilio_call_sid = $1
        RETURNING *
        "#,
    )
    .bind(twilio_call_sid)
    .bind(status)
    .bind(duration_seconds)
    .bind(transcript)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("CallLog with sid {twilio_call_sid} not found")))?;
    Ok(call_log)
}

pub async fn set_call_log_sid(
    pool: &PgPool,
    id: Uuid,
    twilio_call_sid: &str,
) -> Result<CallLog, AppError> {
    let call_log = sqlx::query_as::<_, CallLog>(
        r#"
        UPDATE call_logs SET twilio_call_sid = $2, updated_at = NOW()
        WHERE id = $1
        RETURNING *
        "#,
    )
    .bind(id)
    .bind(twilio_call_sid)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("CallLog {id} not found")))?;
    Ok(call_log)
}

pub async fn get_call_log_by_report(
    pool: &PgPool,
    report_id: Uuid,
) -> Result<Option<CallLog>, AppError> {
    let call_log = sqlx::query_as::<_, CallLog>(
        "SELECT * FROM call_logs WHERE report_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(report_id)
    .fetch_optional(pool)
    .await?;
    Ok(call_log)
}

pub async fn list_call_logs(pool: &PgPool, limit: i64) -> Result<Vec<CallLog>, AppError> {
    let call_logs =
        sqlx::query_as::<_, CallLog>("SELECT * FROM call_logs ORDER BY created_at DESC LIMIT $1")
            .bind(limit)
            .fetch_all(pool)
            .await?;
    Ok(call_logs)
}

pub async fn add_conversation_message(
    pool: &PgPool,
    call_log_id: Uuid,
    role: &str,
    content: &str,
) -> Result<ConversationMessage, AppError> {
    let msg = sqlx::query_as::<_, ConversationMessage>(
        r#"
        INSERT INTO conversation_messages (id, call_log_id, role, content, created_at)
        VALUES ($1, $2, $3, $4, NOW())
        RETURNING *
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(call_log_id)
    .bind(role)
    .bind(content)
    .fetch_one(pool)
    .await?;
    Ok(msg)
}

pub async fn get_conversation_messages(
    pool: &PgPool,
    call_log_id: Uuid,
) -> Result<Vec<ConversationMessage>, AppError> {
    let messages = sqlx::query_as::<_, ConversationMessage>(
        "SELECT * FROM conversation_messages WHERE call_log_id = $1 ORDER BY created_at ASC",
    )
    .bind(call_log_id)
    .fetch_all(pool)
    .await?;
    Ok(messages)
}
