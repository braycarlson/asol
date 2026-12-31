use std::time::Duration;

use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Request, RequestBuilder};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::authorization::Authorization;
use crate::certificate;
use crate::error::Error;

#[derive(Clone)]
pub struct Client {
    base: String,
    credential: String,
    http: reqwest::Client,
}

impl Client {
    pub fn new(authorization: &Authorization, timeout_ms: u64) -> Result<Self, Error> {
        assert!(timeout_ms > 0);
        assert!(authorization.port > 0);

        let root = reqwest::Certificate::from_pem(certificate::PEM)?;

        let http = reqwest::Client::builder()
            .add_root_certificate(root)
            .danger_accept_invalid_hostnames(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_millis(timeout_ms))
            .build()?;

        Ok(Self {
            base: authorization.address_http(),
            credential: format!("Basic {}", authorization.credential()),
            http,
        })
    }

    pub async fn delete<Output: DeserializeOwned>(&self, uri: &str) -> Result<Output, Error> {
        assert!(uri.starts_with('/'));

        let request = self.http.delete(self.url(uri)).build()?;

        self.request(request).await
    }

    pub async fn get<Output: DeserializeOwned>(&self, uri: &str) -> Result<Output, Error> {
        assert!(uri.starts_with('/'));

        let request = self.http.get(self.url(uri)).build()?;

        self.request(request).await
    }

    pub async fn patch<Body: Serialize + Sync, Output: DeserializeOwned>(
        &self,
        uri: &str,
        body: &Body,
    ) -> Result<Output, Error> {
        assert!(uri.starts_with('/'));

        let body = serde_json::to_vec(body)?;
        let request = self.http.patch(self.url(uri)).body(body).build()?;

        self.request(request).await
    }

    pub async fn post<Body: Serialize + Sync, Output: DeserializeOwned>(
        &self,
        uri: &str,
        body: &Body,
    ) -> Result<Output, Error> {
        assert!(uri.starts_with('/'));

        let body = serde_json::to_vec(body)?;
        let request = self.http.post(self.url(uri)).body(body).build()?;

        self.request(request).await
    }

    pub async fn put<Body: Serialize + Sync, Output: DeserializeOwned>(
        &self,
        uri: &str,
        body: &Body,
    ) -> Result<Output, Error> {
        assert!(uri.starts_with('/'));

        let body = serde_json::to_vec(body)?;
        let request = self.http.put(self.url(uri)).body(body).build()?;

        self.request(request).await
    }

    fn url(&self, uri: &str) -> String {
        assert_ne!(self.base, "");
        assert!(uri.starts_with('/'));

        format!("{}{}", self.base, uri)
    }

    async fn request<Output: DeserializeOwned>(&self, request: Request) -> Result<Output, Error> {
        assert_eq!(request.url().host_str(), Some("127.0.0.1"));
        assert!(self.credential.starts_with("Basic "));

        let response = RequestBuilder::from_parts(self.http.clone(), request)
            .header(ACCEPT, "application/json")
            .header(AUTHORIZATION, self.credential.as_str())
            .header(CONTENT_TYPE, "application/json")
            .send()
            .await?;

        let code = response.status().as_u16();
        let bytes = response.bytes().await?;

        if !(200..300).contains(&code) {
            let body = String::from_utf8_lossy(&bytes).into_owned();

            return Err(Error::Status { body, code });
        }

        if bytes.is_empty() {
            let value = serde_json::from_value(Value::Null)?;

            return Ok(value);
        }

        let value = serde_json::from_slice(&bytes)?;

        Ok(value)
    }
}
