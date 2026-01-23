use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub struct AnthropicClient {
    client: reqwest::Client,
    api_key: String,
}

#[derive(Serialize)]
struct MessageRequest {
    model: String,
    max_tokens: u32,
    system: String,
    messages: Vec<ChatMessage>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Deserialize)]
struct MessageResponse {
    content: Vec<ContentBlock>,
}

#[derive(Deserialize)]
struct ContentBlock {
    text: String,
}

impl AnthropicClient {
    pub fn new(api_key: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_key,
        }
    }

    pub async fn respond_to_operator(
        &self,
        report_context: &ReportContext,
        conversation: &[ChatMessage],
        operator_question: &str,
    ) -> anyhow::Result<String> {
        let system_prompt = format!(
            r#"You are helping report a parking violation to a city operator. Be concise and natural - you're speaking on a phone call.

Report details:
- Caller: {} (callback: {})
- License plate: {}
- Location: {}
- Description: {}

Respond naturally to the operator's questions. Keep responses brief and to the point - this is a phone conversation. Only provide information relevant to the question. If asked something you don't know, say you don't have that information."#,
            report_context.caller_name,
            report_context.callback_number,
            report_context.license_plate,
            report_context.location,
            report_context.description.as_deref().unwrap_or("No additional details")
        );

        let mut messages = conversation.to_vec();
        messages.push(ChatMessage {
            role: "user".into(),
            content: operator_question.into(),
        });

        let request = MessageRequest {
            model: "claude-sonnet-4-20250514".into(),
            max_tokens: 150,
            system: system_prompt,
            messages,
        };

        let response = self
            .client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&request)
            .send()
            .await?;

        if !response.status().is_success() {
            let error_text = response.text().await?;
            anyhow::bail!("Anthropic API error: {}", error_text);
        }

        let message: MessageResponse = response.json().await?;
        let text = message
            .content
            .first()
            .map(|c| c.text.clone())
            .unwrap_or_default();

        Ok(text)
    }
}

pub struct ReportContext {
    pub caller_name: String,
    pub callback_number: String,
    pub license_plate: String,
    pub location: String,
    pub description: Option<String>,
}
