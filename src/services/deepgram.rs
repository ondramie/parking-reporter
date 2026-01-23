use futures::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Clone)]
pub struct DeepgramClient {
    api_key: String,
}

#[derive(Debug, Deserialize)]
pub struct DeepgramResponse {
    pub channel: Option<Channel>,
    #[allow(dead_code)]
    pub is_final: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct Channel {
    pub alternatives: Vec<Alternative>,
}

#[derive(Debug, Deserialize)]
pub struct Alternative {
    pub transcript: String,
    #[allow(dead_code)]
    pub confidence: f64,
}

impl DeepgramClient {
    pub fn new(api_key: String) -> Self {
        Self { api_key }
    }

    pub async fn stream_transcription(
        &self,
        mut audio_rx: mpsc::Receiver<Vec<u8>>,
        transcript_tx: mpsc::Sender<String>,
    ) -> anyhow::Result<()> {
        let url = format!(
            "wss://api.deepgram.com/v1/listen?encoding=mulaw&sample_rate=8000&channels=1&model=nova-2&punctuate=true&interim_results=false"
        );

        let request = http::Request::builder()
            .uri(&url)
            .header("Authorization", format!("Token {}", self.api_key))
            .header("Host", "api.deepgram.com")
            .header("Upgrade", "websocket")
            .header("Connection", "Upgrade")
            .header("Sec-WebSocket-Key", tokio_tungstenite::tungstenite::handshake::client::generate_key())
            .header("Sec-WebSocket-Version", "13")
            .body(())?;

        let (ws_stream, _) = connect_async(request).await?;
        let (mut write, mut read) = ws_stream.split();

        tracing::info!("Connected to Deepgram");

        let send_handle = tokio::spawn(async move {
            while let Some(audio) = audio_rx.recv().await {
                if write.send(Message::Binary(audio)).await.is_err() {
                    break;
                }
            }
            let _ = write.send(Message::Close(None)).await;
        });

        while let Some(msg) = read.next().await {
            match msg {
                Ok(Message::Text(text)) => {
                    if let Ok(response) = serde_json::from_str::<DeepgramResponse>(&text) {
                        if let Some(channel) = response.channel {
                            if let Some(alt) = channel.alternatives.first() {
                                if !alt.transcript.is_empty() {
                                    tracing::debug!("Transcript: {}", alt.transcript);
                                    let _ = transcript_tx.send(alt.transcript.clone()).await;
                                }
                            }
                        }
                    }
                }
                Ok(Message::Close(_)) => break,
                Err(e) => {
                    tracing::error!("Deepgram WebSocket error: {}", e);
                    break;
                }
                _ => {}
            }
        }

        send_handle.abort();
        Ok(())
    }
}
