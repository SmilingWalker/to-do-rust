//! The AI weekly report: the week's review, sent to a language model that
//! writes a short summary of it.
//!
//! Any OpenAI-compatible chat endpoint works (OpenAI, DeepSeek, Moonshot,
//! 智谱, Ollama, LM Studio…); the address, the model and the key are settings.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::http;

/// Where and how to reach the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    /// Base address of an OpenAI-compatible API, e.g. `https://api.openai.com/v1`.
    pub base_url: String,
    pub model: String,
    /// The API key as stored: protected with DPAPI by the app, never plain.
    pub api_key: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        AiSettings {
            base_url: "https://api.openai.com/v1".into(),
            model: "gpt-4o-mini".into(),
            api_key: String::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AiError {
    #[error("还没有填写 API Key，在设置的「AI 周报」里填好再试")]
    NoKey,
    #[error("连不上 AI 服务，请检查网络或接口地址：{0}")]
    Network(String),
    #[error("AI 服务拒绝了请求（HTTP {status}）{detail}")]
    Rejected { status: u16, detail: String },
    #[error("AI 服务返回了无法识别的内容")]
    Unreadable,
}

/// What the model is asked to do with the week.
pub const SYSTEM_PROMPT: &str =
    "你是一位简洁、务实的效率教练。根据用户这一周的待办记录，用中文写一份简短的周报：\
先用一两句话概括这一周，再列出亮点、需要注意的地方（延期、积压、集中在一起的负担），\
最后给出不超过三条的下周建议。语气友好、具体，引用记录里真实的事项，不要空话套话；\
全文不超过 300 字，用 Markdown 小标题和短列表，不要加表格。";

/// The address chat completions are posted to.
fn endpoint(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    }
}

/// What is posted to the endpoint.
fn request_body(model: &str, system: &str, user: &str) -> Value {
    json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user },
        ],
        "temperature": 0.7,
        "stream": false,
    })
}

/// The text of the reply, from the first choice. Reasoning models put their
/// thinking in a `<think>` block, which is dropped.
fn content_from(response: &str) -> Option<String> {
    let json: Value = serde_json::from_str(response).ok()?;
    let content = &json.pointer("/choices/0/message/content")?;
    let text = match content {
        Value::String(text) => text.clone(),
        // Some providers answer with an array of parts.
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part.get("text")?.as_str())
            .collect::<Vec<_>>()
            .join(""),
        _ => return None,
    };
    Some(strip_thinking(&text).trim().to_string())
}

/// Remove `<think>…</think>` blocks, closed or running to the end.
fn strip_thinking(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find("<think>") {
        out.push_str(&rest[..open]);
        rest = &rest[open + "<think>".len()..];
        rest = match rest.find("</think>") {
            Some(close) => &rest[close + "</think>".len()..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// Turn an error reply into a message, quoting the provider's explanation
/// when it gives one.
fn rejection(status: u16, body: &str) -> AiError {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|json| {
            json.pointer("/error/message")
                .or_else(|| json.get("message"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|message| !message.is_empty())
                .map(str::to_string)
        })
        .map(|message| format!("：{message}"))
        .unwrap_or_default();
    AiError::Rejected { status, detail }
}

fn post(url: &str, api_key: &str, body: &Value) -> Result<String, AiError> {
    let mut response = http::agent(Duration::from_secs(90))
        .post(url)
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Content-Type", "application/json")
        .send_json(body.clone())
        .map_err(|error| match error {
            ureq::Error::StatusCode(status) => rejection(status, ""),
            other => AiError::Network(other.to_string()),
        })?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| AiError::Network(error.to_string()))?;
    if status >= 400 {
        return Err(rejection(status, &text));
    }
    Ok(text)
}

/// Ask the model something and return its reply.
pub fn chat(
    base_url: &str,
    model: &str,
    api_key: &str,
    system: &str,
    user: &str,
) -> Result<String, AiError> {
    if api_key.trim().is_empty() {
        return Err(AiError::NoKey);
    }
    let model = model.trim();
    if model.is_empty() {
        return Err(AiError::Unreadable);
    }
    let response = post(
        &endpoint(base_url),
        api_key,
        &request_body(model, system, user),
    )?;
    content_from(&response).ok_or(AiError::Unreadable)
}

/// What the model is told about the week.
pub fn prompt(week: &str, review: &str, upcoming: &str) -> String {
    let upcoming = upcoming.trim();
    format!(
        "以下是 {week} 这一周的待办记录，按完成日期统计：\n\n{}\n\n下周已经安排的待办：\n{}",
        review.trim(),
        if upcoming.is_empty() {
            "（暂无）"
        } else {
            upcoming
        }
    )
}

/// Write the report of a week from its review and what is coming up.
pub fn weekly_report(
    settings: &AiSettings,
    api_key: &str,
    week: &str,
    review: &str,
    upcoming: &str,
) -> Result<String, AiError> {
    chat(
        &settings.base_url,
        &settings.model,
        api_key,
        SYSTEM_PROMPT,
        &prompt(week, review, upcoming),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_endpoint_ends_in_chat_completions() {
        assert_eq!(
            endpoint("https://api.openai.com/v1"),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            endpoint(" https://api.deepseek.com/v1/ "),
            "https://api.deepseek.com/v1/chat/completions"
        );
        assert_eq!(
            endpoint("http://127.0.0.1:11434/v1/chat/completions/"),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
    }

    #[test]
    fn the_request_is_a_plain_chat_completion() {
        let body = request_body("gpt-4o-mini", "system text", "user text");
        assert_eq!(body["model"], "gpt-4o-mini");
        assert_eq!(body["stream"], false);
        assert_eq!(body["temperature"], 0.7);
        assert_eq!(
            body["messages"][0],
            json!({ "role": "system", "content": "system text" })
        );
        assert_eq!(
            body["messages"][1],
            json!({ "role": "user", "content": "user text" })
        );
    }

    #[test]
    fn the_reply_is_read_from_the_first_choice() {
        let plain = r###"{"choices":[{"message":{"role":"assistant","content":"## 本周\n- 完成了周报"}}]}"###;
        assert_eq!(
            content_from(plain).as_deref(),
            Some("## 本周\n- 完成了周报")
        );
        let parts = r#"{"choices":[{"message":{"content":[{"type":"text","text":"一"},{"type":"text","text":"二"}]}}]}"#;
        assert_eq!(content_from(parts).as_deref(), Some("一二"));
        let thinking = r###"{"choices":[{"message":{"content":"<think>用户这周很忙</think>## 本周\n做得不错"}}]}"###;
        assert_eq!(content_from(thinking).as_deref(), Some("## 本周\n做得不错"));
        assert!(content_from("not json").is_none());
        assert!(content_from(r#"{"choices":[]}"#).is_none());
        assert_eq!(strip_thinking("前<think>没想完"), "前");
        assert_eq!(
            strip_thinking("<think>a</think>中<think>b</think>后"),
            "中后"
        );
    }

    #[test]
    fn error_replies_become_messages() {
        let error = rejection(
            401,
            r#"{"error":{"message":"Invalid API key","type":"invalid_request_error"}}"#,
        );
        assert_eq!(
            error.to_string(),
            "AI 服务拒绝了请求（HTTP 401）：Invalid API key"
        );
        assert_eq!(
            rejection(429, r#"{"message":"rate limited"}"#).to_string(),
            "AI 服务拒绝了请求（HTTP 429）：rate limited"
        );
        assert_eq!(
            rejection(500, "<html>oops</html>").to_string(),
            "AI 服务拒绝了请求（HTTP 500）"
        );
        assert_eq!(
            rejection(502, "").to_string(),
            "AI 服务拒绝了请求（HTTP 502）"
        );
    }

    #[test]
    fn no_key_no_request() {
        let settings = AiSettings::default();
        assert!(matches!(
            weekly_report(&settings, "", "w", "r", "u"),
            Err(AiError::NoKey)
        ));
        assert!(matches!(
            weekly_report(&settings, "  ", "w", "r", "u"),
            Err(AiError::NoKey)
        ));
        // The settings' own key is the stored (protected) one, not what gets sent.
        assert!(settings.api_key.is_empty());
        assert_eq!(AiSettings::default().model, "gpt-4o-mini");
    }

    #[test]
    fn the_prompt_carries_the_week_and_what_is_coming() {
        let text = prompt("11-30 – 12-06", "完成 4 项\n", "- 写周报\n");
        assert!(text.starts_with("以下是 11-30 – 12-06 这一周的待办记录"));
        assert!(text.contains("完成 4 项\n\n下周已经安排的待办：\n- 写周报"));
        assert!(prompt("w", "r", "  ").ends_with("下周已经安排的待办：\n（暂无）"));
    }

    /// Talks to a real endpoint; run with `TODO_APP_AI_KEY` (and optionally
    /// `TODO_APP_AI_BASE`, `TODO_APP_AI_MODEL`) set:
    /// `cargo test -p todo-core -- --ignored live`.
    #[test]
    #[ignore]
    fn live_weekly_report() {
        let Ok(key) = std::env::var("TODO_APP_AI_KEY") else {
            eprintln!("no TODO_APP_AI_KEY: skipped");
            return;
        };
        let settings = AiSettings {
            base_url: std::env::var("TODO_APP_AI_BASE")
                .unwrap_or_else(|_| AiSettings::default().base_url),
            model: std::env::var("TODO_APP_AI_MODEL")
                .unwrap_or_else(|_| AiSettings::default().model),
            api_key: String::new(),
        };
        let report = weekly_report(
            &settings,
            &key,
            "11-30 – 12-06",
            "完成 4 项（子待办 0），新增 7 项，按时完成 4，延期完成 0\n\n## 周二 11-30\n\n- 写周报\n- 开会\n",
            "- 准备季度汇报",
        )
        .expect("report");
        eprintln!("{report}");
        assert!(!report.trim().is_empty());
    }
}
