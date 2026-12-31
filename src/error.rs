use thiserror::Error as ThisError;

#[derive(Debug, ThisError)]
pub enum Error {
    #[error("the connector is already running")]
    AlreadyRunning,

    #[error("the {field} authorization value is malformed: {value}")]
    AuthorizationFieldInvalid { field: &'static str, value: String },

    #[error("the authorization flags were missing or malformed")]
    AuthorizationInvalid,

    #[error("the operation was cancelled")]
    Cancelled,

    #[error("the event channel is closed")]
    ChannelClosed,

    #[error("http: {0}")]
    Http(#[from] reqwest::Error),

    #[error("json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("the login did not complete after {attempts} attempt(s)")]
    LoginTimedOut { attempts: u32 },

    #[error("{process} could not be found after {attempts} attempt(s)")]
    ProcessNotFound { attempts: u32, process: String },

    #[error("the client was not ready after {attempts} attempt(s)")]
    ReadyTimedOut { attempts: u32 },

    #[error("status {code}: {body}")]
    Status { body: String, code: u16 },

    #[error("tls: {0}")]
    Tls(#[from] native_tls::Error),

    #[error("websocket: {0}")]
    WebSocket(#[from] tokio_tungstenite::tungstenite::Error),

    #[error("the websocket sent {frames} frame(s) without an event")]
    WebSocketFlooded { frames: u32 },

    #[error("the websocket was idle for {idle_ms} ms")]
    WebSocketTimedOut { idle_ms: u64 },
}
