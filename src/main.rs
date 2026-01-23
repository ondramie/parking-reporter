mod api;
mod config;
mod db;
mod error;
mod services;
mod setup;

use sqlx::postgres::PgPoolOptions;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::services::{RetellClient, TwilioSipClient};

#[derive(Clone)]
pub struct AppState {
    pub pool: sqlx::PgPool,
    pub twilio_sip: TwilioSipClient,
    pub retell: RetellClient,
    pub agent_id: String,
    pub phone_number: String,
    pub destination_number: String,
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

    let twilio_sip = TwilioSipClient::new(
        config.twilio_account_sid.clone(),
        config.twilio_auth_token.clone(),
    );
    let retell = RetellClient::new(config.retell_api_key.clone());

    let (agent_id, phone_number) = setup::ensure_setup(
        &pool,
        &twilio_sip,
        &retell,
        &config.twilio_phone_number_sid,
        &config.caller_name,
        &config.callback_number,
    )
    .await?;

    tracing::info!(agent_id = %agent_id, phone_number = %phone_number, "Setup complete");

    let state = AppState {
        pool,
        twilio_sip,
        retell,
        agent_id,
        phone_number,
        destination_number: config.destination_number,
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
