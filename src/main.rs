mod api;
mod call_flow;
mod config;
mod db;
mod error;
mod services;

use sqlx::postgres::PgPoolOptions;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::services::{AnthropicClient, DeepgramClient, ElevenLabsClient, TwilioClient};

#[derive(Clone)]
pub struct AppState {
    pub pool: sqlx::PgPool,
    pub twilio: TwilioClient,
    pub elevenlabs: ElevenLabsClient,
    pub deepgram: DeepgramClient,
    pub anthropic: AnthropicClient,
    pub app_base_url: String,
    pub caller_name: String,
    pub callback_number: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let env = std::env::var("APP_ENV").unwrap_or_else(|_| "local".into());
    dotenvy::from_filename(format!(".env.{env}")).ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = config::Config::from_env()?;

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await?;

    tracing::info!("Connected to database");

    let state = AppState {
        pool,
        twilio: TwilioClient::new(config.twilio),
        elevenlabs: ElevenLabsClient::new(config.elevenlabs),
        deepgram: DeepgramClient::new(config.deepgram_api_key),
        anthropic: AnthropicClient::new(config.anthropic_api_key),
        app_base_url: config.app_base_url,
        caller_name: config.caller_name,
        callback_number: config.callback_number,
    };

    let app = api::router(state).layer(TraceLayer::new_for_http());

    let addr = format!("{}:{}", config.host, config.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("Listening on {addr}");

    axum::serve(listener, app).await?;
    Ok(())
}
