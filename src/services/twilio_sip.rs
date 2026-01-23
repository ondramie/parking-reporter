use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub struct TwilioSipClient {
    client: reqwest::Client,
    account_sid: String,
    auth_token: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct TrunkResponse {
    pub sid: String,
    pub friendly_name: Option<String>,
    pub domain_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct CredentialListResponse {
    pub sid: String,
    pub friendly_name: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct CredentialResponse {
    pub sid: String,
    pub username: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct OriginationUrlResponse {
    pub sid: String,
    pub sip_url: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct PhoneNumberResponse {
    pub sid: String,
    pub phone_number: String,
}

#[derive(Debug, Serialize)]
pub struct SipTrunkSetup {
    pub trunk_sid: String,
    pub termination_uri: String,
    pub sip_username: String,
    pub sip_password: String,
    pub phone_number: String,
}

impl TwilioSipClient {
    pub fn new(account_sid: String, auth_token: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            account_sid,
            auth_token,
        }
    }

    pub async fn setup_sip_trunk_for_retell(
        &self,
        phone_number_sid: &str,
        phone_number: &str,
    ) -> anyhow::Result<SipTrunkSetup> {
        let mut trunk = match self.get_existing_trunk().await? {
            Some(t) => {
                tracing::info!(trunk_sid = %t.sid, "Using existing SIP trunk");
                t
            }
            None => {
                let t = self.create_trunk("retell-parking-reporter").await?;
                tracing::info!(trunk_sid = %t.sid, "Created SIP trunk");
                t
            }
        };

        if trunk.domain_name.is_none() {
            trunk = self.set_trunk_domain(&trunk.sid, "retell-parking").await?;
            tracing::info!(domain = ?trunk.domain_name, "Set termination domain");
        }

        let (cred_list, password) = match self.get_existing_credential_list().await? {
            Some(cl) => {
                tracing::info!(cred_list_sid = %cl.sid, "Using existing credential list");
                let pw = generate_password();
                let _ = self.add_credential(&cl.sid, "retell-user", &pw).await;
                (cl, pw)
            }
            None => {
                let cl = self.create_credential_list("retell-creds").await?;
                tracing::info!(cred_list_sid = %cl.sid, "Created credential list");
                let pw = generate_password();
                let _ = self.add_credential(&cl.sid, "retell-user", &pw).await?;
                tracing::info!("Added SIP credentials");
                (cl, pw)
            }
        };

        let _ = self
            .set_trunk_credential_list(&trunk.sid, &cred_list.sid)
            .await;
        tracing::info!("Credential list associated with trunk");

        let _ = self
            .add_origination_url(&trunk.sid, "sip:sip.retellai.com")
            .await;
        tracing::info!("Origination URL configured");

        let _ = self
            .associate_phone_number(&trunk.sid, phone_number_sid)
            .await;
        tracing::info!(phone = %phone_number, "Phone number associated with trunk");

        let termination_uri = trunk
            .domain_name
            .unwrap_or_else(|| format!("{}.pstn.twilio.com", trunk.sid));

        Ok(SipTrunkSetup {
            trunk_sid: trunk.sid,
            termination_uri,
            sip_username: "retell-user".to_string(),
            sip_password: password,
            phone_number: phone_number.to_string(),
        })
    }

    async fn get_existing_trunk(&self) -> anyhow::Result<Option<TrunkResponse>> {
        let res = self
            .client
            .get("https://trunking.twilio.com/v1/Trunks")
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .send()
            .await?;

        if !res.status().is_success() {
            return Ok(None);
        }

        #[derive(Deserialize)]
        struct ListResponse {
            trunks: Vec<TrunkResponse>,
        }
        let list: ListResponse = res.json().await?;
        Ok(list.trunks.into_iter().next())
    }

    async fn create_trunk(&self, name: &str) -> anyhow::Result<TrunkResponse> {
        let res = self
            .client
            .post("https://trunking.twilio.com/v1/Trunks")
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&[("FriendlyName", name)])
            .send()
            .await?;

        if !res.status().is_success() {
            let text = res.text().await?;
            anyhow::bail!("Failed to create trunk: {}", text);
        }
        Ok(res.json().await?)
    }

    async fn set_trunk_domain(
        &self,
        trunk_sid: &str,
        domain_prefix: &str,
    ) -> anyhow::Result<TrunkResponse> {
        let url = format!("https://trunking.twilio.com/v1/Trunks/{}", trunk_sid);
        let domain = format!("{}.pstn.twilio.com", domain_prefix);
        let res = self
            .client
            .post(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&[("DomainName", &domain)])
            .send()
            .await?;

        if !res.status().is_success() {
            let text = res.text().await?;
            anyhow::bail!("Failed to set trunk domain: {}", text);
        }
        Ok(res.json().await?)
    }

    async fn get_existing_credential_list(&self) -> anyhow::Result<Option<CredentialListResponse>> {
        let url = format!(
            "https://api.twilio.com/2010-04-01/Accounts/{}/SIP/CredentialLists.json",
            self.account_sid
        );
        let res = self
            .client
            .get(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .send()
            .await?;

        if !res.status().is_success() {
            return Ok(None);
        }

        #[derive(Deserialize)]
        struct ListResponse {
            credential_lists: Vec<CredentialListResponse>,
        }
        let list: ListResponse = res.json().await?;
        Ok(list.credential_lists.into_iter().next())
    }

    async fn create_credential_list(&self, name: &str) -> anyhow::Result<CredentialListResponse> {
        let url = format!(
            "https://api.twilio.com/2010-04-01/Accounts/{}/SIP/CredentialLists.json",
            self.account_sid
        );
        let res = self
            .client
            .post(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&[("FriendlyName", name)])
            .send()
            .await?;

        if !res.status().is_success() {
            let text = res.text().await?;
            anyhow::bail!("Failed to create credential list: {}", text);
        }
        Ok(res.json().await?)
    }

    async fn add_credential(
        &self,
        cred_list_sid: &str,
        username: &str,
        password: &str,
    ) -> anyhow::Result<CredentialResponse> {
        let url = format!(
            "https://api.twilio.com/2010-04-01/Accounts/{}/SIP/CredentialLists/{}/Credentials.json",
            self.account_sid, cred_list_sid
        );
        let res = self
            .client
            .post(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&[("Username", username), ("Password", password)])
            .send()
            .await?;

        if !res.status().is_success() {
            let text = res.text().await?;
            anyhow::bail!("Failed to add credential: {}", text);
        }
        Ok(res.json().await?)
    }

    async fn set_trunk_credential_list(
        &self,
        trunk_sid: &str,
        cred_list_sid: &str,
    ) -> anyhow::Result<()> {
        let url = format!(
            "https://trunking.twilio.com/v1/Trunks/{}/CredentialLists",
            trunk_sid
        );
        let res = self
            .client
            .post(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&[("CredentialListSid", cred_list_sid)])
            .send()
            .await?;

        if !res.status().is_success() {
            let text = res.text().await?;
            anyhow::bail!("Failed to set trunk credential list: {}", text);
        }
        Ok(())
    }

    async fn add_origination_url(
        &self,
        trunk_sid: &str,
        sip_url: &str,
    ) -> anyhow::Result<OriginationUrlResponse> {
        let url = format!(
            "https://trunking.twilio.com/v1/Trunks/{}/OriginationUrls",
            trunk_sid
        );
        let res = self
            .client
            .post(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&[
                ("FriendlyName", "Retell"),
                ("SipUrl", sip_url),
                ("Priority", "1"),
                ("Weight", "1"),
                ("Enabled", "true"),
            ])
            .send()
            .await?;

        if !res.status().is_success() {
            let text = res.text().await?;
            anyhow::bail!("Failed to add origination URL: {}", text);
        }
        Ok(res.json().await?)
    }

    async fn associate_phone_number(
        &self,
        trunk_sid: &str,
        phone_number_sid: &str,
    ) -> anyhow::Result<()> {
        let url = format!(
            "https://trunking.twilio.com/v1/Trunks/{}/PhoneNumbers",
            trunk_sid
        );
        let res = self
            .client
            .post(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&[("PhoneNumberSid", phone_number_sid)])
            .send()
            .await?;

        if !res.status().is_success() {
            let text = res.text().await?;
            anyhow::bail!("Failed to associate phone number: {}", text);
        }
        Ok(())
    }

    pub async fn list_phone_numbers(&self) -> anyhow::Result<Vec<PhoneNumberResponse>> {
        let url = format!(
            "https://api.twilio.com/2010-04-01/Accounts/{}/IncomingPhoneNumbers.json",
            self.account_sid
        );
        let res = self
            .client
            .get(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .send()
            .await?;

        if !res.status().is_success() {
            let text = res.text().await?;
            anyhow::bail!("Failed to list phone numbers: {}", text);
        }

        #[derive(Deserialize)]
        struct ListResponse {
            incoming_phone_numbers: Vec<PhoneNumberResponse>,
        }
        let list: ListResponse = res.json().await?;
        Ok(list.incoming_phone_numbers)
    }
}

fn generate_password() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("Retell1{:X}", seed)
}
