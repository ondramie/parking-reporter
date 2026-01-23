use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

use crate::db::{self, CreateReport};
use crate::error::AppError;
use crate::services::retell::CreateCallRequest;
use crate::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(portal))
        .route("/health", get(health))
        .route("/api/status", get(get_status))
        .route("/api/reports", post(create_report).get(list_reports))
        .route("/api/reports/:id", get(get_report))
        .route("/api/trigger-call/:report_id", post(trigger_call))
        .route("/api/call-logs", get(list_call_logs))
        .route("/api/call-logs/:id", get(get_call_log))
        .route("/api/call-logs/:id/sync", post(sync_call_log))
        .route("/api/call-logs/:id/messages", get(get_call_messages))
        .route("/retell/webhook", post(retell_webhook))
        .with_state(state)
}

async fn health() -> &'static str {
    "ok"
}

async fn portal() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/html")],
        include_str!("../../static/index.html"),
    )
}

async fn get_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "agent_id": state.agent_id,
        "phone_number": state.phone_number,
        "destination_number": state.destination_number,
    }))
}

async fn create_report(
    State(state): State<AppState>,
    Json(input): Json<CreateReport>,
) -> Result<impl IntoResponse, AppError> {
    let report = db::create_report(&state.pool, input).await?;
    Ok((StatusCode::CREATED, Json(report)))
}

async fn get_report(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<db::Report>, AppError> {
    let report = db::get_report(&state.pool, id).await?;
    Ok(Json(report))
}

async fn list_reports(State(state): State<AppState>) -> Result<Json<Vec<db::Report>>, AppError> {
    let reports = db::list_reports(&state.pool, 100).await?;
    Ok(Json(reports))
}

async fn trigger_call(
    State(state): State<AppState>,
    Path(report_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let report = db::get_report(&state.pool, report_id).await?;
    let mut call_log = db::create_call_log(&state.pool, report_id).await?;

    let dynamic_vars = serde_json::json!({
        "license_plate": report.license_plate,
        "location": report.location,
        "cross_street": report.cross_street.as_deref().unwrap_or("not provided"),
        "vehicle_color": report.vehicle_color.as_deref().unwrap_or("unknown"),
        "vehicle_make": report.vehicle_make.as_deref().unwrap_or("unknown"),
        "vehicle_model": report.vehicle_model.as_deref().unwrap_or("unknown"),
        "violation_type": report.violation_type.as_deref().unwrap_or("parking violation"),
        "description": report.description.as_deref().unwrap_or("No additional details"),
        "observed_at": report.observed_at.map(|t| t.format("%B %d at %I:%M %p").to_string()).unwrap_or_else(|| "recently".to_string()),
    });

    let call = state
        .retell
        .create_call(CreateCallRequest {
            from_number: state.phone_number.clone(),
            to_number: state.destination_number.clone(),
            agent_id: state.agent_id.clone(),
            retell_llm_dynamic_variables: Some(dynamic_vars),
        })
        .await
        .map_err(|e| {
            tracing::error!("Retell create_call failed: {e}");
            AppError::Internal(e)
        })?;

    call_log = db::set_call_log_sid(&state.pool, call_log.id, &call.call_id).await?;

    tracing::info!(
        report_id = %report.id,
        call_id = %call.call_id,
        "Call initiated via Retell"
    );

    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({
            "message": "Call initiated",
            "call_log_id": call_log.id,
            "retell_call_id": call.call_id
        })),
    ))
}

async fn list_call_logs(State(state): State<AppState>) -> Result<Json<Vec<db::CallLog>>, AppError> {
    let logs = db::list_call_logs(&state.pool, 100).await?;
    Ok(Json(logs))
}

async fn get_call_log(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<db::CallLog>, AppError> {
    let log = sqlx::query_as::<_, db::CallLog>("SELECT * FROM call_logs WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("CallLog {id} not found")))?;
    Ok(Json(log))
}

async fn sync_call_log(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<db::CallLog>, AppError> {
    let log = sqlx::query_as::<_, db::CallLog>("SELECT * FROM call_logs WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("CallLog {id} not found")))?;

    let call_sid = log
        .twilio_call_sid
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("No call SID to sync".into()))?;

    let call_details = state.retell.get_call(call_sid).await.map_err(|e| {
        tracing::error!("Failed to fetch call from Retell: {e}");
        AppError::Internal(e)
    })?;

    let status = match call_details.call_status.as_str() {
        "ongoing" => db::CallStatus::InProgress,
        "ended" => db::CallStatus::Completed,
        "error" => db::CallStatus::Failed,
        _ => db::CallStatus::Initiated,
    };

    let updated = db::update_call_log_by_sid_with_transcript(
        &state.pool,
        call_sid,
        status,
        None,
        call_details.transcript,
    )
    .await?;

    Ok(Json(updated))
}

async fn get_call_messages(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<db::ConversationMessage>>, AppError> {
    let messages = db::get_conversation_messages(&state.pool, id).await?;
    Ok(Json(messages))
}

#[derive(Debug, Deserialize)]
struct RetellWebhook {
    event: String,
    call: RetellCallData,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct RetellCallData {
    call_id: String,
    call_status: String,
    transcript: Option<String>,
    #[serde(default)]
    call_analysis: Option<serde_json::Value>,
}

async fn retell_webhook(
    State(state): State<AppState>,
    Json(payload): Json<RetellWebhook>,
) -> StatusCode {
    tracing::info!(
        event = %payload.event,
        call_id = %payload.call.call_id,
        status = %payload.call.call_status,
        transcript = ?payload.call.transcript.as_ref().map(|t| t.len()),
        "Retell webhook"
    );

    let status = match payload.call.call_status.as_str() {
        "ongoing" => db::CallStatus::InProgress,
        "ended" => db::CallStatus::Completed,
        "error" => db::CallStatus::Failed,
        _ => db::CallStatus::Initiated,
    };

    if let Err(e) = db::update_call_log_by_sid_with_transcript(
        &state.pool,
        &payload.call.call_id,
        status,
        None,
        payload.call.transcript.clone(),
    )
    .await
    {
        tracing::error!("Failed to update call log: {e}");
    }

    StatusCode::OK
}
