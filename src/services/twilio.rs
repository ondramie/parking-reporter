use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::config::TwilioConfig;

#[derive(Clone)]
pub struct TwilioClient {
    client: Client,
    config: TwilioConfig,
}

#[derive(Debug, Serialize)]
struct CreateCallRequest {
    #[serde(rename = "To")]
    to: String,
    #[serde(rename = "From")]
    from: String,
    #[serde(rename = "Url")]
    url: String,
    #[serde(rename = "StatusCallback")]
    status_callback: String,
}

#[derive(Debug, Deserialize)]
pub struct CallResponse {
    pub sid: String,
    pub status: String,
}

impl TwilioClient {
    pub fn new(config: TwilioConfig) -> Self {
        Self {
            client: Client::new(),
            config,
        }
    }

    pub fn destination_number(&self) -> &str {
        &self.config.destination_number
    }

    pub async fn make_call(&self, to: &str, webhook_base_url: &str, report_id: &str) -> Result<CallResponse> {
        let url = format!(
            "https://api.twilio.com/2010-04-01/Accounts/{}/Calls.json",
            self.config.account_sid
        );

        let auth = STANDARD.encode(format!("{}:{}", self.config.account_sid, self.config.auth_token));

        let response = self
            .client
            .post(&url)
            .header("Authorization", format!("Basic {auth}"))
            .form(&CreateCallRequest {
                to: to.to_string(),
                from: self.config.phone_number.clone(),
                url: format!("{webhook_base_url}/twilio/voice/{report_id}"),
                status_callback: format!("{webhook_base_url}/twilio/status"),
            })
            .send()
            .await?;

        if !response.status().is_success() {
            let error_text = response.text().await?;
            anyhow::bail!("Twilio API error: {error_text}");
        }

        let call: CallResponse = response.json().await?;
        Ok(call)
    }
}
