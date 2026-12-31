use crate::settings::Settings;

pub fn maybe_rewrite(text: &str, settings: &Settings) -> String {
    if !settings.ai_rewrite || settings.ai_key.trim().is_empty() || text.trim().is_empty() {
        return text.to_string();
    }
    match rewrite(text, settings) {
        Ok(out) if !out.trim().is_empty() => out,
        Ok(_) => text.to_string(),
        Err(err) => {
            log::warn!("AI rewrite skipped: {err}");
            text.to_string()
        }
    }
}

fn rewrite(text: &str, settings: &Settings) -> anyhow::Result<String> {
    let tone = match settings.ai_tone.as_str() {
        "professional" => "Rewrite the dictation in a clear professional tone.",
        "concise" => "Rewrite the dictation to be concise. Keep the meaning.",
        _ => "Rewrite the dictation in a natural casual tone.",
    };
    let endpoint = settings.ai_endpoint.trim_end_matches('/');
    let url = format!("{endpoint}/chat/completions");
    let body = serde_json::json!({
        "model": settings.ai_model,
        "temperature": 0.2,
        "messages": [
            {"role": "system", "content": format!("{tone} Return only the rewritten text. Do not add quotes or commentary.")},
            {"role": "user", "content": text}
        ]
    });
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()?;
    let resp = client
        .post(url)
        .bearer_auth(settings.ai_key.trim())
        .json(&body)
        .send()?
        .error_for_status()?;
    let v: serde_json::Value = resp.json()?;
    let out = v["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(out)
}
