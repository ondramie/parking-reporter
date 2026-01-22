use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::{self, CreateReport};
use crate::error::AppError;

pub fn router(pool: PgPool) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/reports", post(create_report).get(list_reports))
        .route("/api/reports/{id}", get(get_report))
        .route("/api/trigger-call/{report_id}", post(trigger_call))
        .route("/twilio/voice", post(twilio_voice_webhook))
        .route("/twilio/status", post(twilio_status_webhook))
        .with_state(pool)
}

async fn health() -> &'static str {
    "ok"
}

async fn create_report(
    State(pool): State<PgPool>,
    Json(input): Json<CreateReport>,
) -> Result<impl IntoResponse, AppError> {
    let report = db::create_report(&pool, input).await?;
    Ok((StatusCode::CREATED, Json(report)))
}

async fn get_report(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<db::Report>, AppError> {
    let report = db::get_report(&pool, id).await?;
    Ok(Json(report))
}

async fn list_reports(State(pool): State<PgPool>) -> Result<Json<Vec<db::Report>>, AppError> {
    let reports = db::list_reports(&pool, 100).await?;
    Ok(Json(reports))
}

async fn trigger_call(
    State(pool): State<PgPool>,
    Path(report_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let _report = db::get_report(&pool, report_id).await?;
    let call_log = db::create_call_log(&pool, report_id).await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({
            "message": "Call initiated (stub)",
            "call_log_id": call_log.id
        })),
    ))
}

async fn twilio_voice_webhook() -> impl IntoResponse {
    let twiml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Response>
    <Say>This is a placeholder for the parking violation report system.</Say>
    <Hangup/>
</Response>"#;
    ([(header::CONTENT_TYPE, "application/xml")], twiml)
}

async fn twilio_status_webhook() -> StatusCode {
    StatusCode::OK
}
