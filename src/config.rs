use std::env;

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub host: String,
    pub port: u16,
    pub twilio_account_sid: String,
    pub twilio_auth_token: String,
    pub twilio_phone_number_sid: String,
    pub retell_api_key: String,
    pub destination_number: String,
    pub caller_name: String,
    pub callback_number: String,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            database_url: env::var("DATABASE_URL")?,
            host: env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into()),
            port: env::var("PORT").unwrap_or_else(|_| "3000".into()).parse()?,
            twilio_account_sid: env::var("TWILIO_ACCOUNT_SID")?,
            twilio_auth_token: env::var("TWILIO_AUTH_TOKEN")?,
            twilio_phone_number_sid: env::var("TWILIO_PHONE_NUMBER_SID")?,
            retell_api_key: env::var("RETELL_API_KEY")?,
            destination_number: env::var("DESTINATION_NUMBER")?,
            caller_name: env::var("CALLER_NAME")?,
            callback_number: env::var("CALLBACK_NUMBER")?,
        })
    }
}
