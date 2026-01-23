use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub struct RetellClient {
    client: reqwest::Client,
    api_key: String,
}

#[derive(Debug, Serialize)]
pub struct CreateLlmRequest {
    pub model: String,
    pub general_prompt: String,
    pub begin_message: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LlmResponse {
    pub llm_id: String,
}

#[derive(Debug, Serialize)]
pub struct CreateAgentRequest {
    pub agent_name: String,
    pub voice_id: String,
    pub response_engine: ResponseEngine,
    pub enable_backchannel: bool,
}

#[derive(Debug, Serialize)]
pub struct ResponseEngine {
    #[serde(rename = "type")]
    pub engine_type: String,
    pub llm_id: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct AgentResponse {
    pub agent_id: String,
    pub agent_name: String,
}

#[derive(Debug, Serialize)]
pub struct BuyNumberRequest {
    pub area_code: String,
}

#[derive(Debug, Serialize)]
pub struct ImportNumberRequest {
    pub phone_number: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub termination_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sip_trunk_auth_username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sip_trunk_auth_password: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct PhoneNumberResponse {
    pub phone_number: String,
    pub phone_number_pretty: String,
}

#[derive(Debug, Serialize)]
pub struct CreateCallRequest {
    pub from_number: String,
    pub to_number: String,
    pub agent_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retell_llm_dynamic_variables: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct CallResponse {
    pub call_id: String,
    pub agent_id: String,
    pub call_status: String,
}

#[derive(Debug, Deserialize)]
pub struct CallDetails {
    pub call_id: String,
    pub call_status: String,
    pub transcript: Option<String>,
    pub recording_url: Option<String>,
    pub call_analysis: Option<serde_json::Value>,
}

impl RetellClient {
    pub fn new(api_key: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_key,
        }
    }

    async fn request<T: serde::de::DeserializeOwned>(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<impl Serialize>,
    ) -> anyhow::Result<T> {
        let url = format!("https://api.retellai.com{}", path);
        let mut req = self
            .client
            .request(method, &url)
            .header("Authorization", format!("Bearer {}", self.api_key));

        if let Some(b) = body {
            req = req.json(&b);
        }

        let res = req.send().await?;
        if !res.status().is_success() {
            let status = res.status();
            let text = res.text().await?;
            anyhow::bail!("Retell API error {}: {}", status, text);
        }
        Ok(res.json().await?)
    }

    pub async fn create_llm(&self, req: CreateLlmRequest) -> anyhow::Result<LlmResponse> {
        self.request(reqwest::Method::POST, "/create-retell-llm", Some(req))
            .await
    }

    pub async fn create_agent(&self, req: CreateAgentRequest) -> anyhow::Result<AgentResponse> {
        self.request(reqwest::Method::POST, "/create-agent", Some(req))
            .await
    }

    pub async fn get_agent(&self, agent_id: &str) -> anyhow::Result<AgentResponse> {
        self.request::<AgentResponse>(
            reqwest::Method::GET,
            &format!("/get-agent/{}", agent_id),
            None::<()>,
        )
        .await
    }

    pub async fn list_agents(&self) -> anyhow::Result<Vec<AgentResponse>> {
        self.request(reqwest::Method::GET, "/list-agents", None::<()>)
            .await
    }

    pub async fn buy_phone_number(&self, area_code: &str) -> anyhow::Result<PhoneNumberResponse> {
        let req = BuyNumberRequest {
            area_code: area_code.to_string(),
        };
        self.request(reqwest::Method::POST, "/create-phone-number", Some(req))
            .await
    }

    pub async fn list_phone_numbers(&self) -> anyhow::Result<Vec<PhoneNumberResponse>> {
        self.request(reqwest::Method::GET, "/list-phone-numbers", None::<()>)
            .await
    }

    pub async fn import_phone_number(
        &self,
        phone_number: &str,
    ) -> anyhow::Result<PhoneNumberResponse> {
        let req = ImportNumberRequest {
            phone_number: phone_number.to_string(),
            termination_uri: None,
            sip_trunk_auth_username: None,
            sip_trunk_auth_password: None,
        };
        self.request(reqwest::Method::POST, "/import-phone-number", Some(req))
            .await
    }

    pub async fn import_phone_number_with_sip(
        &self,
        phone_number: &str,
        termination_uri: &str,
        username: &str,
        password: &str,
    ) -> anyhow::Result<PhoneNumberResponse> {
        let req = ImportNumberRequest {
            phone_number: phone_number.to_string(),
            termination_uri: Some(termination_uri.to_string()),
            sip_trunk_auth_username: Some(username.to_string()),
            sip_trunk_auth_password: Some(password.to_string()),
        };
        self.request(reqwest::Method::POST, "/import-phone-number", Some(req))
            .await
    }

    pub async fn create_call(&self, req: CreateCallRequest) -> anyhow::Result<CallResponse> {
        self.request(reqwest::Method::POST, "/v2/create-phone-call", Some(req))
            .await
    }

    pub async fn get_call(&self, call_id: &str) -> anyhow::Result<CallDetails> {
        self.request::<CallDetails>(
            reqwest::Method::GET,
            &format!("/v2/get-call/{}", call_id),
            None::<()>,
        )
        .await
    }

    pub async fn set_phone_number_agent(
        &self,
        phone_number: &str,
        agent_id: &str,
    ) -> anyhow::Result<PhoneNumberResponse> {
        #[derive(Serialize)]
        struct UpdateRequest {
            outbound_agent_id: String,
        }
        self.request(
            reqwest::Method::PATCH,
            &format!("/update-phone-number/{}", phone_number),
            Some(UpdateRequest {
                outbound_agent_id: agent_id.to_string(),
            }),
        )
        .await
    }

    pub async fn update_phone_number_sip(
        &self,
        phone_number: &str,
        termination_uri: &str,
        username: &str,
        password: &str,
    ) -> anyhow::Result<PhoneNumberResponse> {
        #[derive(Serialize)]
        struct UpdateRequest {
            termination_uri: String,
            sip_trunk_auth_username: String,
            sip_trunk_auth_password: String,
        }
        self.request(
            reqwest::Method::PATCH,
            &format!("/update-phone-number/{}", phone_number),
            Some(UpdateRequest {
                termination_uri: termination_uri.to_string(),
                sip_trunk_auth_username: username.to_string(),
                sip_trunk_auth_password: password.to_string(),
            }),
        )
        .await
    }
}
