use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::Value;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Bytes;
use tokio_tungstenite::tungstenite::Message as Frame;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::http::header::AUTHORIZATION;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{
    Connector,
    MaybeTlsStream,
    WebSocketStream,
    connect_async_tls_with_config,
};

use crate::authorization::Authorization;
use crate::certificate;
use crate::error::Error;
use crate::event::{EventKind, Message};

const CLOSE_FRAMES_MAX: u32 = 64;
const FRAME_BYTES_MAX: usize = 4 * 1024 * 1024;
const MESSAGE_BYTES_MAX: usize = 16 * 1024 * 1024;
const READ_FRAMES_MAX: u32 = 65536;
const WAMP_EVENT: u64 = 8;
const WAMP_SUBSCRIBE: u64 = 5;
const WAMP_UNSUBSCRIBE: u64 = 6;

const _: () = assert!(CLOSE_FRAMES_MAX > 0);
const _: () = assert!(READ_FRAMES_MAX > 0);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payload {
    data: Value,
    event_type: String,
    uri: String,
}

pub(crate) enum Received {
    Closed,
    Message(Message),
}

pub(crate) struct WebSocket {
    received_last: Instant,
    stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl WebSocket {
    pub(crate) async fn connect(authorization: &Authorization) -> Result<Self, Error> {
        let address = authorization.address_websocket();

        assert!(address.starts_with("wss://"));

        let mut request = address.into_client_request()?;
        let credential = format!("Basic {}", authorization.credential());

        assert_ne!(credential, "");

        let header = HeaderValue::from_str(&credential).map_err(|_| Error::AuthorizationInvalid)?;

        request.headers_mut().insert(AUTHORIZATION, header);

        let root = native_tls::Certificate::from_pem(certificate::PEM)?;

        let tls = native_tls::TlsConnector::builder()
            .add_root_certificate(root)
            .danger_accept_invalid_hostnames(true)
            .build()?;

        let config = WebSocketConfig::default()
            .max_message_size(Some(MESSAGE_BYTES_MAX))
            .max_frame_size(Some(FRAME_BYTES_MAX));

        let (stream, _) = connect_async_tls_with_config(
            request,
            Some(config),
            false,
            Some(Connector::NativeTls(tls)),
        )
        .await?;

        Ok(Self { received_last: Instant::now(), stream })
    }

    pub(crate) async fn subscribe(&mut self, topic: &str) -> Result<(), Error> {
        assert_ne!(topic, "");

        let frame = serde_json::to_string(&(WAMP_SUBSCRIBE, topic))?;

        self.stream.send(Frame::text(frame)).await?;

        Ok(())
    }

    pub(crate) async fn unsubscribe(&mut self, topic: &str) -> Result<(), Error> {
        assert_ne!(topic, "");

        let frame = serde_json::to_string(&(WAMP_UNSUBSCRIBE, topic))?;

        self.stream.send(Frame::text(frame)).await?;

        Ok(())
    }

    pub(crate) async fn ping(&mut self) -> Result<(), Error> {
        self.stream.send(Frame::Ping(Bytes::new())).await?;

        Ok(())
    }

    pub(crate) fn idle(&self) -> Duration {
        self.received_last.elapsed()
    }

    pub(crate) async fn read(&mut self) -> Result<Received, Error> {
        for _frame in 0..READ_FRAMES_MAX {
            let Some(frame) = self.stream.next().await else {
                return Ok(Received::Closed);
            };

            self.received_last = Instant::now();

            match frame? {
                Frame::Close(_) => return Ok(Received::Closed),
                Frame::Text(text) => {
                    if let Some(message) = parse_event(text.as_str()) {
                        return Ok(Received::Message(message));
                    }
                }
                _ => {}
            }
        }

        Err(Error::WebSocketFlooded { frames: READ_FRAMES_MAX })
    }

    pub(crate) async fn close(&mut self) {
        let _ = self.stream.close(None).await;

        for _frame in 0..CLOSE_FRAMES_MAX {
            match self.stream.next().await {
                None | Some(Err(_) | Ok(Frame::Close(_))) => return,
                Some(Ok(_)) => {}
            }
        }
    }
}

#[must_use]
pub fn parse_event(text: &str) -> Option<Message> {
    if text.is_empty() {
        return None;
    }

    let value: Value = serde_json::from_str(text).ok()?;

    let Value::Array(mut array) = value else {
        return None;
    };

    if array.len() != 3 {
        return None;
    }

    let opcode = array[0].as_u64()?;

    if opcode != WAMP_EVENT {
        return None;
    }

    let data = array.swap_remove(2);
    let payload: Payload = serde_json::from_value(data).ok()?;
    let kind = EventKind::from_name(&payload.event_type)?;

    debug_assert_ne!(payload.uri, "");

    Some(Message { data: payload.data, kind, uri: payload.uri })
}
