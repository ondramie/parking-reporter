use anyhow::Result;
use bytes::Bytes;
use reqwest::Client;
use serde::Serialize;

use crate::config::ElevenLabsConfig;

#[derive(Clone)]
pub struct ElevenLabsClient {
    client: Client,
    config: ElevenLabsConfig,
}

#[derive(Serialize)]
struct TextToSpeechRequest {
    text: String,
    model_id: String,
}

impl ElevenLabsClient {
    pub fn new(config: ElevenLabsConfig) -> Self {
        Self {
            client: Client::new(),
            config,
        }
    }

    pub async fn text_to_speech(&self, text: &str) -> Result<Bytes> {
        let url = format!(
            "https://api.elevenlabs.io/v1/text-to-speech/{}",
            self.config.voice_id
        );

        let response = self
            .client
            .post(&url)
            .header("xi-api-key", &self.config.api_key)
            .header("Content-Type", "application/json")
            .json(&TextToSpeechRequest {
                text: text.to_string(),
                model_id: "eleven_monolingual_v1".to_string(),
            })
            .send()
            .await?;

        if !response.status().is_success() {
            let error_text = response.text().await?;
            anyhow::bail!("ElevenLabs API error: {error_text}");
        }

        let audio = response.bytes().await?;
        Ok(audio)
    }
}
