use super::AiConfig;
use serde_json::{Value, json};
use windows::{
    Foundation::Uri,
    Storage::Streams::UnicodeEncoding,
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCookieUsageBehavior},
        HttpClient, HttpMethod, HttpRequestMessage, HttpStringContent,
    },
    core::HSTRING,
};

pub fn complete(config: &AiConfig, system: &str, user: &str) -> Result<String, String> {
    let endpoint = config.chat_endpoint()?;
    let body = json!({
        "model": config.model_name(),
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user}
        ],
        "temperature": 0.7,
        "max_tokens": 300
    });
    let filter = HttpBaseProtocolFilter::new().map_err(|error| error.to_string())?;
    filter
        .SetAllowUI(false)
        .map_err(|error| error.to_string())?;
    filter
        .SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)
        .map_err(|error| error.to_string())?;
    let client = HttpClient::Create(&filter).map_err(|error| error.to_string())?;
    let uri = Uri::CreateUri(&HSTRING::from(endpoint)).map_err(|error| error.to_string())?;
    let request = HttpRequestMessage::Create(
        &HttpMethod::Post().map_err(|error| error.to_string())?,
        &uri,
    )
    .map_err(|error| error.to_string())?;
    let headers = request.Headers().map_err(|error| error.to_string())?;
    headers
        .TryAppendWithoutValidation(
            &HSTRING::from("Authorization"),
            &HSTRING::from(format!("Bearer {}", config.api_key())),
        )
        .map_err(|error| error.to_string())?;
    let content = HttpStringContent::CreateFromStringWithEncodingAndMediaType(
        &HSTRING::from(body.to_string()),
        UnicodeEncoding::Utf8,
        &HSTRING::from("application/json"),
    )
    .map_err(|error| error.to_string())?;
    request
        .SetContent(&content)
        .map_err(|error| error.to_string())?;
    let response = client
        .SendRequestAsync(&request)
        .and_then(|operation| operation.join())
        .map_err(|error| format!("AI request failed: {error}"))?;
    let status = response.StatusCode().map_err(|error| error.to_string())?.0;
    let text = response
        .Content()
        .and_then(|content| content.ReadAsStringAsync())
        .and_then(|operation| operation.join())
        .map_err(|error| format!("AI response failed: {error}"))?
        .to_string_lossy();
    let json = serde_json::from_str::<Value>(&text)
        .map_err(|_| format!("AI returned invalid JSON ({status})"))?;
    if !(200..300).contains(&status) {
        let message = json
            .pointer("/error/message")
            .and_then(Value::as_str)
            .or_else(|| json.get("message").and_then(Value::as_str))
            .unwrap_or("Unknown AI API error");
        return Err(format!("AI API error {status}: {message}"));
    }
    let content = json
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "AI returned an empty response".to_owned())?;
    Ok(content.to_owned())
}
