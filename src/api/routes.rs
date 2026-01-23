use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::call_flow::handle_media_stream;
use crate::db::{self, CreateReport};
use crate::error::AppError;
use crate::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(portal))
        .route("/health", get(health))
        .route("/api/reports", post(create_report).get(list_reports))
        .route("/api/reports/:id", get(get_report))
        .route("/api/call-logs", get(list_call_logs))
        .route("/api/call-logs/:id/messages", get(get_call_messages))
        .route("/api/trigger-call/:report_id", post(trigger_call))
        .route("/twilio/voice/:report_id", post(twilio_voice_webhook))
        .route("/twilio/stream/:report_id", get(twilio_stream_websocket))
        .route("/twilio/status", post(twilio_status_webhook))
        .route("/audio/:report_id", get(audio_endpoint))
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

async fn list_call_logs(State(state): State<AppState>) -> Result<Json<Vec<db::CallLog>>, AppError> {
    let logs = db::list_call_logs(&state.pool, 100).await?;
    Ok(Json(logs))
}

async fn get_call_messages(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<db::ConversationMessage>>, AppError> {
    let messages = db::get_conversation_messages(&state.pool, id).await?;
    Ok(Json(messages))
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

    let call_response = state
        .twilio
        .make_call(state.twilio.destination_number(), &state.app_base_url, &report_id.to_string())
        .await
        .map_err(|e| AppError::Internal(e))?;

    call_log = db::set_call_log_sid(&state.pool, call_log.id, &call_response.sid).await?;

    tracing::info!(
        report_id = %report.id,
        call_sid = %call_response.sid,
        "Call initiated"
    );

    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({
            "message": "Call initiated",
            "call_log_id": call_log.id,
            "twilio_call_sid": call_response.sid
        })),
    ))
}

async fn twilio_voice_webhook(
    State(state): State<AppState>,
    Path(report_id): Path<Uuid>,
) -> impl IntoResponse {
    let stream_url = format!(
        "{}/twilio/stream/{}",
        state.app_base_url.replace("http://", "wss://").replace("https://", "wss://"),
        report_id
    );
    let twiml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Response>
    <Pause length="2"/>
    <Play digits="1"/>
    <Pause length="3"/>
    <Play digits="2"/>
    <Pause length="5"/>
    <Connect>
        <Stream url="{}" />
    </Connect>
</Response>"#,
        stream_url
    );
    ([(header::CONTENT_TYPE, "application/xml")], twiml)
}

async fn audio_endpoint(
    State(state): State<AppState>,
    Path(report_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let report = db::get_report(&state.pool, report_id).await?;
    let description = report.description.as_deref().unwrap_or("No additional details");

    let plate_spaced = report.license_plate.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    let callback_spaced = state.callback_number.chars().filter(|c| c.is_numeric()).map(|c| c.to_string()).collect::<Vec<_>>().join(" ");

    let text = format!(
        "I want to report a parking violation. \
        My name is {} and you can reach me at {}. \
        The license plate number is {}. \
        The vehicle is located at {}. \
        {}. \
        Thank you.",
        state.caller_name,
        callback_spaced,
        plate_spaced,
        report.location,
        description
    );

    let audio: bytes::Bytes = state
        .elevenlabs
        .text_to_speech(&text)
        .await
        .map_err(AppError::Internal)?;

    Ok(([(header::CONTENT_TYPE, "audio/mpeg")], audio))
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct TwilioStatusCallback {
    #[serde(rename = "CallSid")]
    call_sid: String,
    #[serde(rename = "CallStatus")]
    call_status: String,
    #[serde(rename = "CallDuration")]
    call_duration: Option<String>,
}

async fn twilio_status_webhook(
    State(state): State<AppState>,
    Form(callback): Form<TwilioStatusCallback>,
) -> StatusCode {
    tracing::info!(
        call_sid = %callback.call_sid,
        status = %callback.call_status,
        duration = ?callback.call_duration,
        "Twilio status callback"
    );

    let status = match callback.call_status.as_str() {
        "queued" | "ringing" => db::CallStatus::Ringing,
        "in-progress" => db::CallStatus::InProgress,
        "completed" => db::CallStatus::Completed,
        "busy" => db::CallStatus::Busy,
        "no-answer" => db::CallStatus::NoAnswer,
        "failed" | "canceled" => db::CallStatus::Failed,
        _ => db::CallStatus::Failed,
    };

    let duration = callback
        .call_duration
        .as_ref()
        .and_then(|d| d.parse::<i32>().ok());

    if let Err(e) = db::update_call_log_by_sid(&state.pool, &callback.call_sid, status, duration).await {
        tracing::error!("Failed to update call log: {e}");
    }

    StatusCode::OK
}

async fn twilio_stream_websocket(
    State(state): State<AppState>,
    Path(report_id): Path<Uuid>,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, AppError> {
    let report = db::get_report(&state.pool, report_id).await?;
    let state = Arc::new(state);

    Ok(ws.on_upgrade(move |socket| handle_media_stream(socket, state, report)))
}
