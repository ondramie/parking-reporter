use sqlx::PgPool;

use crate::services::retell::{CreateAgentRequest, CreateLlmRequest, ResponseEngine};
use crate::services::{RetellClient, TwilioSipClient};

pub async fn ensure_setup(
    pool: &PgPool,
    twilio_sip: &TwilioSipClient,
    retell: &RetellClient,
    twilio_phone_number_sid: &str,
    caller_name: &str,
    callback_number: &str,
) -> anyhow::Result<(String, String)> {
    let agent_id = get_setting(pool, "retell_agent_id").await?;
    let phone_number = get_setting(pool, "retell_phone_number").await?;

    if let (Some(agent_id), Some(phone_number)) = (agent_id, phone_number) {
        tracing::info!("Using existing configuration");
        retell
            .set_phone_number_agent(&phone_number, &agent_id)
            .await?;
        return Ok((agent_id, phone_number));
    }

    tracing::info!("Running first-time setup...");

    let agent_id = if let Some(id) = get_setting(pool, "retell_agent_id").await? {
        id
    } else {
        tracing::info!("Creating Retell agent...");
        let id = create_retell_agent(retell, caller_name, callback_number).await?;
        set_setting(pool, "retell_agent_id", &id).await?;
        id
    };

    let phone_number = if let Some(num) = get_setting(pool, "retell_phone_number").await? {
        num
    } else {
        tracing::info!("Setting up SIP trunk...");

        let twilio_numbers = twilio_sip.list_phone_numbers().await?;
        let phone = twilio_numbers
            .iter()
            .find(|n| n.sid == twilio_phone_number_sid)
            .ok_or_else(|| anyhow::anyhow!("Phone number SID not found in Twilio account"))?;

        let sip_setup = twilio_sip
            .setup_sip_trunk_for_retell(twilio_phone_number_sid, &phone.phone_number)
            .await?;

        tracing::info!(trunk_sid = %sip_setup.trunk_sid, "SIP trunk created");

        let phone_number = match retell
            .import_phone_number_with_sip(
                &phone.phone_number,
                &sip_setup.termination_uri,
                &sip_setup.sip_username,
                &sip_setup.sip_password,
            )
            .await
        {
            Ok(n) => n.phone_number,
            Err(e) if e.to_string().contains("already exists") => {
                tracing::info!("Phone number already in Retell, updating SIP credentials");
                retell
                    .update_phone_number_sip(
                        &phone.phone_number,
                        &sip_setup.termination_uri,
                        &sip_setup.sip_username,
                        &sip_setup.sip_password,
                    )
                    .await?;
                phone.phone_number.clone()
            }
            Err(e) => return Err(e),
        };

        set_setting(pool, "retell_phone_number", &phone_number).await?;
        set_setting(pool, "sip_trunk_sid", &sip_setup.trunk_sid).await?;
        set_setting(pool, "sip_password", &sip_setup.sip_password).await?;

        phone_number
    };

    retell
        .set_phone_number_agent(&phone_number, &agent_id)
        .await?;
    tracing::info!("Linked phone number to agent for outbound calls");

    Ok((agent_id, phone_number))
}

async fn create_retell_agent(
    retell: &RetellClient,
    caller_name: &str,
    callback_number: &str,
) -> anyhow::Result<String> {
    let prompt = format!(
        r#"You are calling to report a parking violation to the city.

## Violation Details (from dynamic variables)

- {{{{license_plate}}}} - License plate
- {{{{location}}}} - Street address
- {{{{cross_street}}}} - Nearest intersection
- {{{{vehicle_color}}}} - Vehicle color
- {{{{vehicle_make}}}} - Make (Honda, Toyota, etc.)
- {{{{vehicle_model}}}} - Model (Civic, Camry, etc.)
- {{{{violation_type}}}} - Type of violation
- {{{{description}}}} - Additional details
- {{{{observed_at}}}} - When first observed

## Caller Info (only if asked)

- Name: {caller_name}
- Callback: {callback_number}

## Navigating Phone Systems

If you reach an automated system:
- Press 1 for English if prompted
- Choose parking enforcement or code compliance
- Say "parking violation" or "representative" if needed

## How to Report

When someone answers, get straight to the point:

"Hi, I'd like to report a vehicle that's been parked for over 72 hours."

Then give details naturally:
- "It's on {{{{location}}}}, near {{{{cross_street}}}}"
- "It's a {{{{vehicle_color}}}} {{{{vehicle_make}}}} {{{{vehicle_model}}}}"
- "Plate number is..." (spell using NATO: 3-November-Papa-Golf-2-9-7)
- "It's been there since {{{{observed_at}}}}"

## NATO Alphabet

A-Alpha, B-Bravo, C-Charlie, D-Delta, E-Echo, F-Foxtrot, G-Golf, H-Hotel, I-India, J-Juliet, K-Kilo, L-Lima, M-Mike, N-November, O-Oscar, P-Papa, Q-Quebec, R-Romeo, S-Sierra, T-Tango, U-Uniform, V-Victor, W-Whiskey, X-X-ray, Y-Yankee, Z-Zulu

## If They Ask Questions

"Is it blocking a driveway?"
- No, it's just been parked on the public street for too long.

"Is it blocking a fire hydrant?"
- No, it's not blocking anything, just exceeding the 72-hour limit.

"Is anyone in the vehicle?"
- No, the vehicle appears to be unoccupied.

"How long has it been there?"
- Use {{{{observed_at}}}}, e.g. "Since Monday" or "It's been over 4 days now."

"What's your name?"
- {caller_name}

"Can I get a callback number?"
- Sure, it's {callback_number} (spell it out digit by digit with pauses)

"Are you the owner of the property?"
- I'm a resident in the area.

"What's your address?"
- I live nearby on the same street.

"Is this an emergency?"
- No, not an emergency.

"Is the vehicle abandoned?"
- I'm not sure if it's abandoned, but it hasn't moved in several days.

"Can you see the VIN?"
- No, I don't have that.

"What color is the vehicle?"
- It's {{{{vehicle_color}}}}.

"What kind of car is it?"
- It's a {{{{vehicle_make}}}} {{{{vehicle_model}}}}.

"Is it a commercial vehicle?"
- It's a {{{{vehicle_make}}}} {{{{vehicle_model}}}}. (Let them determine if it's commercial)

"Do you want to remain anonymous?"
- No, you can use the contact info I gave.

"Will you be available if an officer needs to contact you?"
- Yes, you can reach me at the callback number.

Any question you can't answer:
- "I don't have that information, sorry."

## Style

- Be direct and natural, like a normal person reporting something
- Don't over-explain or be overly formal
- Answer questions briefly
- Thank them at the end"#,
    );

    let llm = retell
        .create_llm(CreateLlmRequest {
            model: "gpt-4o".into(),
            general_prompt: prompt,
            begin_message: None,
        })
        .await?;

    let agent = retell
        .create_agent(CreateAgentRequest {
            agent_name: "Parking Reporter".into(),
            voice_id: "11labs-Adrian".into(),
            response_engine: ResponseEngine {
                engine_type: "retell-llm".into(),
                llm_id: llm.llm_id,
            },
            enable_backchannel: true,
        })
        .await?;

    Ok(agent.agent_id)
}

async fn get_setting(pool: &PgPool, key: &str) -> anyhow::Result<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| r.0))
}

async fn set_setting(pool: &PgPool, key: &str, value: &str) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES ($1, $2)
         ON CONFLICT (key) DO UPDATE SET value = $2, updated_at = NOW()",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}
