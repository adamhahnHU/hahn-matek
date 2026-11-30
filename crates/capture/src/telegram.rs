//! Thin Telegram Bot API client (ADR-010): only the six methods the bridge uses, behind the [`TelegramApi`] trait so
//! gate 7 can feed recorded `getUpdates` JSON. Requests carry the bot token in the URL path (Telegram's design), so
//! **no error or log line from this module ever contains a URL** — failures are reduced to [`ApiError`] codes.

use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Failure of one Bot API call (stable codes; no URLs, no response bodies).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    /// 401: the token was revoked or is wrong.
    #[error("telegram token rejected")]
    Unauthorized,
    /// 409: a webhook is set or another program polls this bot.
    #[error("telegram conflict")]
    Conflict,
    /// 429, with the server's `retry_after` seconds.
    #[error("telegram rate limit")]
    RateLimited { retry_after: u64 },
    /// DNS / connect / TLS / timeout.
    #[error("telegram unreachable")]
    Network,
    /// 5xx.
    #[error("telegram server error")]
    Server,
    /// Any other rejection (400, 403, 404 …) or an unparsable answer.
    #[error("telegram request rejected")]
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotInfo {
    pub id: i64,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub first_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: i64,
    #[serde(default)]
    pub first_name: String,
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    pub id: i64,
    /// `private`, `group`, `supergroup`, `channel`.
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoSize {
    pub file_id: String,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub file_size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub file_id: String,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub file_name: Option<String>,
    #[serde(default)]
    pub file_size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub message_id: i64,
    #[serde(default)]
    pub from: Option<User>,
    pub chat: Chat,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default)]
    pub photo: Option<Vec<PhotoSize>>,
    #[serde(default)]
    pub document: Option<Document>,
    #[serde(default)]
    pub media_group_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub update_id: i64,
    #[serde(default)]
    pub message: Option<Message>,
}

/// Result of `getFile`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub file_path: String,
    #[serde(default)]
    pub file_size: Option<u64>,
}

/// The Bot API methods used by the bridge.
#[async_trait]
pub trait TelegramApi: Send + Sync {
    async fn get_me(&self) -> Result<BotInfo, ApiError>;
    async fn delete_webhook(&self) -> Result<(), ApiError>;
    /// Long poll (`allowed_updates = ["message"]`); `offset` is the first `update_id` to deliver.
    async fn get_updates(&self, offset: Option<i64>, timeout_secs: u32) -> Result<Vec<Update>, ApiError>;
    async fn get_file(&self, file_id: &str) -> Result<FileInfo, ApiError>;
    async fn download_file(&self, file_path: &str) -> Result<Vec<u8>, ApiError>;
    async fn send_message(&self, chat_id: i64, text: &str) -> Result<(), ApiError>;
}

pub const DEFAULT_BASE_URL: &str = "https://api.telegram.org";

/// `reqwest` implementation (rustls). `base_url` is overridable for tests only.
pub struct HttpTelegram {
    http: reqwest::Client,
    base_url: String,
    token: String,
}

impl std::fmt::Debug for HttpTelegram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpTelegram").finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Envelope {
    ok: bool,
    #[serde(default)]
    result: Value,
    #[serde(default)]
    parameters: Option<Parameters>,
}

#[derive(Deserialize)]
struct Parameters {
    #[serde(default)]
    retry_after: Option<u64>,
}

fn classify(status: u16, retry_after: Option<u64>) -> ApiError {
    match status {
        401 => ApiError::Unauthorized,
        409 => ApiError::Conflict,
        429 => ApiError::RateLimited {
            retry_after: retry_after.unwrap_or(5),
        },
        500..=599 => ApiError::Server,
        _ => ApiError::Rejected,
    }
}

impl HttpTelegram {
    pub fn new(token: impl Into<String>) -> Self {
        Self::with_base_url(token, DEFAULT_BASE_URL)
    }

    pub fn with_base_url(token: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .build()
                .unwrap_or_default(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            token: token.into(),
        }
    }

    async fn call(&self, method: &str, body: Value, timeout: Duration) -> Result<Value, ApiError> {
        let url = format!("{}/bot{}/{method}", self.base_url, self.token);
        let resp = self
            .http
            .post(url)
            .json(&body)
            .timeout(timeout)
            .send()
            .await
            .map_err(|_| ApiError::Network)?;
        let status = resp.status().as_u16();
        let bytes = resp.bytes().await.map_err(|_| ApiError::Network)?;
        let env: Option<Envelope> = serde_json::from_slice(&bytes).ok();
        let retry_after = env
            .as_ref()
            .and_then(|e| e.parameters.as_ref())
            .and_then(|p| p.retry_after);
        match env {
            Some(e) if e.ok && status == 200 => Ok(e.result),
            _ => Err(classify(status, retry_after)),
        }
    }
}

#[async_trait]
impl TelegramApi for HttpTelegram {
    async fn get_me(&self) -> Result<BotInfo, ApiError> {
        let v = self.call("getMe", json!({}), Duration::from_secs(20)).await?;
        serde_json::from_value(v).map_err(|_| ApiError::Rejected)
    }

    async fn delete_webhook(&self) -> Result<(), ApiError> {
        self.call(
            "deleteWebhook",
            json!({"drop_pending_updates": false}),
            Duration::from_secs(20),
        )
        .await
        .map(|_| ())
    }

    async fn get_updates(&self, offset: Option<i64>, timeout_secs: u32) -> Result<Vec<Update>, ApiError> {
        let mut body = json!({"timeout": timeout_secs, "allowed_updates": ["message"]});
        if let Some(o) = offset {
            body["offset"] = json!(o);
        }
        let v = self
            .call(
                "getUpdates",
                body,
                Duration::from_secs(u64::from(timeout_secs) + 20),
            )
            .await?;
        serde_json::from_value(v).map_err(|_| ApiError::Rejected)
    }

    async fn get_file(&self, file_id: &str) -> Result<FileInfo, ApiError> {
        let v = self
            .call("getFile", json!({"file_id": file_id}), Duration::from_secs(20))
            .await?;
        serde_json::from_value(v).map_err(|_| ApiError::Rejected)
    }

    async fn download_file(&self, file_path: &str) -> Result<Vec<u8>, ApiError> {
        let url = format!("{}/file/bot{}/{file_path}", self.base_url, self.token);
        let resp = self
            .http
            .get(url)
            .timeout(Duration::from_secs(120))
            .send()
            .await
            .map_err(|_| ApiError::Network)?;
        let status = resp.status().as_u16();
        if status != 200 {
            return Err(classify(status, None));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|_| ApiError::Network)
    }

    async fn send_message(&self, chat_id: i64, text: &str) -> Result<(), ApiError> {
        self.call(
            "sendMessage",
            json!({"chat_id": chat_id, "text": text}),
            Duration::from_secs(20),
        )
        .await
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn parses_updates_and_sends_offset() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/botTOKEN/getUpdates"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "ok": true,
                "result": [{"update_id": 7, "message": {
                    "message_id": 3, "from": {"id": 42, "first_name": "Éva"},
                    "chat": {"id": 42, "type": "private"},
                    "photo": [{"file_id": "a", "width": 90, "height": 90}, {"file_id": "b", "width": 1280, "height": 960}],
                    "caption": "Sokszínű 11. 84/3"}}]
            })))
            .mount(&server)
            .await;
        let api = HttpTelegram::with_base_url("TOKEN", server.uri());
        let updates = api.get_updates(Some(7), 50).await.unwrap();
        assert_eq!(updates[0].update_id, 7);
        assert_eq!(
            updates[0].message.as_ref().unwrap().photo.as_ref().unwrap().len(),
            2
        );
        let body: Value = serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
        assert_eq!(body["offset"], 7);
        assert_eq!(body["timeout"], 50);
        assert_eq!(body["allowed_updates"], json!(["message"]));
    }

    #[tokio::test]
    async fn status_codes_map_to_stable_errors_without_leaking_the_token() {
        for (status, expected) in [
            (401, ApiError::Unauthorized),
            (409, ApiError::Conflict),
            (502, ApiError::Server),
            (400, ApiError::Rejected),
        ] {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .respond_with(
                    ResponseTemplate::new(status).set_body_json(json!({"ok": false, "error_code": status})),
                )
                .mount(&server)
                .await;
            let err = HttpTelegram::with_base_url("SECRET-TOKEN", server.uri())
                .get_me()
                .await
                .unwrap_err();
            assert_eq!(err, expected);
            assert!(!format!("{err:?} {err}").contains("SECRET-TOKEN"));
        }
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(429).set_body_json(
                    json!({"ok": false, "error_code": 429, "parameters": {"retry_after": 17}}),
                ),
            )
            .mount(&server)
            .await;
        let err = HttpTelegram::with_base_url("T", server.uri())
            .get_me()
            .await
            .unwrap_err();
        assert_eq!(err, ApiError::RateLimited { retry_after: 17 });
    }

    #[tokio::test]
    async fn unreachable_host_is_network_error_with_no_url() {
        let api = HttpTelegram::with_base_url("SECRET-TOKEN", "http://127.0.0.1:1");
        let err = api.get_me().await.unwrap_err();
        assert_eq!(err, ApiError::Network);
        assert!(!err.to_string().contains("SECRET"));
        assert!(!format!("{api:?}").contains("SECRET"));
    }

    #[tokio::test]
    async fn downloads_file_bytes() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/file/botTOKEN/photos/file_1.jpg"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![1u8, 2, 3]))
            .mount(&server)
            .await;
        let api = HttpTelegram::with_base_url("TOKEN", server.uri());
        assert_eq!(
            api.download_file("photos/file_1.jpg").await.unwrap(),
            vec![1, 2, 3]
        );
    }
}
