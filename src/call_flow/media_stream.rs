use axum::extract::ws::{Message, WebSocket};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::db::{self, Report};
use crate::services::{ChatMessage, ReportContext};
use crate::AppState;

#[derive(Debug, Deserialize)]
#[serde(tag = "event")]
#[serde(rename_all = "lowercase")]
enum TwilioMessage {
    Connected {
        #[serde(rename = "streamSid")]
        stream_sid: String,
    },
    Start {
        #[serde(rename = "streamSid")]
        stream_sid: String,
        start: StartMetadata,
    },
    Media {
        #[serde(rename = "streamSid")]
        #[allow(dead_code)]
        stream_sid: String,
        media: MediaPayload,
    },
    Stop {
        #[serde(rename = "streamSid")]
        #[allow(dead_code)]
        stream_sid: String,
    },
}

#[derive(Debug, Deserialize)]
struct StartMetadata {
    #[serde(rename = "callSid")]
    call_sid: String,
}

#[derive(Debug, Deserialize)]
struct MediaPayload {
    payload: String,
}

#[derive(Debug, Serialize)]
struct TwilioMediaMessage {
    event: String,
    #[serde(rename = "streamSid")]
    stream_sid: String,
    media: TwilioMediaPayload,
}

#[derive(Debug, Serialize)]
struct TwilioMediaPayload {
    payload: String,
}

pub async fn handle_media_stream(socket: WebSocket, state: Arc<AppState>, report: Report) {
    let (mut ws_sender, mut ws_receiver) = socket.split();
    let mut has_sent_initial = false;

    tracing::info!(report_id = %report.id, "Media stream connected");

    let (deepgram_tx, deepgram_rx) = mpsc::channel::<Vec<u8>>(64);
    let (transcript_tx, mut transcript_rx) = mpsc::channel::<String>(16);
    let (audio_out_tx, mut audio_out_rx) = mpsc::channel::<Vec<u8>>(32);

    let deepgram = state.deepgram.clone();
    let deepgram_handle = tokio::spawn(async move {
        if let Err(e) = deepgram.stream_transcription(deepgram_rx, transcript_tx).await {
            tracing::error!("Deepgram error: {}", e);
        }
    });

    let call_log_id = match db::get_call_log_by_report(&state.pool, report.id).await {
        Ok(Some(log)) => Some(log.id),
        _ => {
            tracing::warn!("No call log found for report {}", report.id);
            None
        }
    };

    let report_context = ReportContext {
        caller_name: state.caller_name.clone(),
        callback_number: state.callback_number.clone(),
        license_plate: report.license_plate.clone(),
        location: report.location.clone(),
        description: report.description.clone(),
    };

    let anthropic = state.anthropic.clone();
    let elevenlabs = state.elevenlabs.clone();
    let audio_tx_for_conv = audio_out_tx.clone();
    let pool = state.pool.clone();

    let conversation_handle = tokio::spawn(async move {
        let mut conversation_history: Vec<ChatMessage> = Vec::new();

        while let Some(transcript) = transcript_rx.recv().await {
            tracing::info!("Operator said: {}", transcript);

            if let Some(log_id) = call_log_id {
                let _ = db::add_conversation_message(&pool, log_id, "operator", &transcript).await;
            }

            match anthropic.respond_to_operator(&report_context, &conversation_history, &transcript).await {
                Ok(response) => {
                    tracing::info!("AI response: {}", response);

                    if let Some(log_id) = call_log_id {
                        let _ = db::add_conversation_message(&pool, log_id, "assistant", &response).await;
                    }

                    conversation_history.push(ChatMessage {
                        role: "user".into(),
                        content: transcript,
                    });
                    conversation_history.push(ChatMessage {
                        role: "assistant".into(),
                        content: response.clone(),
                    });

                    match elevenlabs.text_to_speech(&response).await {
                        Ok(audio) => {
                            if let Ok(mulaw) = mp3_to_mulaw(&audio) {
                                let _ = audio_tx_for_conv.send(mulaw).await;
                            }
                        }
                        Err(e) => tracing::error!("ElevenLabs error: {}", e),
                    }
                }
                Err(e) => tracing::error!("Anthropic error: {}", e),
            }
        }
    });

    let (sid_tx, mut sid_rx) = mpsc::channel::<String>(1);

    let send_handle = tokio::spawn(async move {
        let stream_sid = sid_rx.recv().await;
        if stream_sid.is_none() {
            return;
        }
        let stream_sid = stream_sid.unwrap();

        while let Some(audio) = audio_out_rx.recv().await {
            let payload = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &audio);
            let msg = TwilioMediaMessage {
                event: "media".into(),
                stream_sid: stream_sid.clone(),
                media: TwilioMediaPayload { payload },
            };
            if let Ok(json) = serde_json::to_string(&msg) {
                if ws_sender.send(Message::Text(json)).await.is_err() {
                    break;
                }
            }
        }
    });

    while let Some(msg) = ws_receiver.next().await {
        match msg {
            Ok(Message::Text(text)) => match serde_json::from_str::<TwilioMessage>(&text) {
                Ok(TwilioMessage::Connected { stream_sid: sid }) => {
                    tracing::info!("Stream connected: {}", sid);
                    let _ = sid_tx.send(sid).await;
                }
                Ok(TwilioMessage::Start { stream_sid: sid, start }) => {
                    tracing::info!("Stream started: {} call: {}", sid, start.call_sid);

                    if !has_sent_initial {
                        has_sent_initial = true;
                        let state_clone = state.clone();
                        let report_clone = report.clone();
                        let tx = audio_out_tx.clone();

                        tokio::spawn(async move {
                            tokio::time::sleep(tokio::time::Duration::from_secs(8)).await;

                            if let Ok(audio) = generate_initial_message(&state_clone, &report_clone).await {
                                if let Ok(mulaw) = mp3_to_mulaw(&audio) {
                                    let _ = tx.send(mulaw).await;
                                }
                            }
                        });
                    }
                }
                Ok(TwilioMessage::Media { media, .. }) => {
                    if let Ok(audio_data) = base64::Engine::decode(
                        &base64::engine::general_purpose::STANDARD,
                        &media.payload,
                    ) {
                        let _ = deepgram_tx.send(audio_data).await;
                    }
                }
                Ok(TwilioMessage::Stop { .. }) => {
                    tracing::info!("Stream stopped");
                    break;
                }
                Err(e) => {
                    tracing::warn!("Failed to parse Twilio message: {}", e);
                }
            },
            Ok(Message::Close(_)) => {
                tracing::info!("WebSocket closed");
                break;
            }
            Err(e) => {
                tracing::error!("WebSocket error: {}", e);
                break;
            }
            _ => {}
        }
    }

    drop(deepgram_tx);
    drop(audio_out_tx);
    deepgram_handle.abort();
    conversation_handle.abort();
    send_handle.abort();

    tracing::info!(report_id = %report.id, "Media stream ended");
}

async fn generate_initial_message(state: &AppState, report: &Report) -> anyhow::Result<bytes::Bytes> {
    let description = report.description.as_deref().unwrap_or("No additional details");
    let plate_spaced = report
        .license_plate
        .chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let callback_spaced = state
        .callback_number
        .chars()
        .filter(|c| c.is_numeric())
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(" ");

    let text = format!(
        "I want to report a parking violation. \
        My name is {} and you can reach me at {}. \
        The license plate number is {}. \
        The vehicle is located at {}. \
        {}. \
        Thank you.",
        state.caller_name, callback_spaced, plate_spaced, report.location, description
    );

    let audio = state.elevenlabs.text_to_speech(&text).await?;
    Ok(audio)
}

fn mp3_to_mulaw(mp3_data: &[u8]) -> anyhow::Result<Vec<u8>> {
    // For now, return empty - proper conversion needs additional crates
    // Twilio expects mulaw 8kHz mono
    // TODO: Add mp3 decoder and mulaw encoder
    tracing::warn!("MP3 to mulaw conversion not implemented - audio will not play");
    Ok(mp3_data.to_vec())
}
