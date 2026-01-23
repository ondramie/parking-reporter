use std::env;

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub app_base_url: String,
    pub host: String,
    pub port: u16,
    pub twilio: TwilioConfig,
    pub elevenlabs: ElevenLabsConfig,
    pub deepgram_api_key: String,
    pub anthropic_api_key: String,
    pub caller_name: String,
    pub callback_number: String,
}

#[derive(Clone)]
pub struct TwilioConfig {
    pub account_sid: String,
    pub auth_token: String,
    pub phone_number: String,
    pub destination_number: String,
}

#[derive(Clone)]
pub struct ElevenLabsConfig {
    pub api_key: String,
    pub voice_id: String,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            database_url: env::var("DATABASE_URL")?,
            app_base_url: env::var("APP_BASE_URL")
                .unwrap_or_else(|_| "http://localhost:3000".into()),
            host: env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into()),
            port: env::var("PORT").unwrap_or_else(|_| "3000".into()).parse()?,
            twilio: TwilioConfig {
                account_sid: env::var("TWILIO_ACCOUNT_SID")?,
                auth_token: env::var("TWILIO_AUTH_TOKEN")?,
                phone_number: env::var("TWILIO_PHONE_NUMBER")?,
                destination_number: env::var("TWILIO_DESTINATION_NUMBER")?,
            },
            elevenlabs: ElevenLabsConfig {
                api_key: env::var("ELEVENLABS_API_KEY")?,
                voice_id: env::var("ELEVENLABS_VOICE_ID")?,
            },
            deepgram_api_key: env::var("DEEPGRAM_API_KEY")?,
            anthropic_api_key: env::var("ANTHROPIC_API_KEY")?,
            caller_name: env::var("CALLER_NAME")?,
            callback_number: env::var("CALLBACK_NUMBER")?,
        })
    }
}
