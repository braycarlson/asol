use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::error::Error;

#[derive(Clone)]
pub struct Authorization {
    pub password: String,
    pub pid: u32,
    pub port: u16,
    pub region: String,
    pub username: String,
}

impl fmt::Debug for Authorization {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Authorization")
            .field("password", &"<redacted>")
            .field("pid", &self.pid)
            .field("port", &self.port)
            .field("region", &self.region)
            .field("username", &self.username)
            .finish()
    }
}

impl Authorization {
    pub fn from_arguments(arguments: &[String]) -> Result<Self, Error> {
        assert_ne!(arguments.len(), 0);

        let mut password = String::new();
        let mut pid: u32 = 0;
        let mut port: u16 = 0;
        let mut region = String::new();

        for argument in arguments {
            let argument = argument.trim_matches('"');

            let Some(flag) = argument.strip_prefix("--") else {
                continue;
            };

            let Some((key, value)) = flag.split_once('=') else {
                continue;
            };

            match key {
                "app-pid" => pid = field_parse("app-pid", value)?,
                "app-port" => port = field_parse("app-port", value)?,
                "region" => region = value.to_string(),
                "remoting-auth-token" => password = value.to_string(),
                _ => {}
            }
        }

        if password.is_empty() {
            return Err(Error::AuthorizationInvalid);
        }

        if port == 0 {
            return Err(Error::AuthorizationInvalid);
        }

        Ok(Self { password, pid, port, region, username: String::from("riot") })
    }

    pub fn from_lockfile(content: &str) -> Result<Self, Error> {
        let content = content.trim();

        if content.is_empty() {
            return Err(Error::AuthorizationInvalid);
        }

        let parts: Vec<&str> = content.splitn(5, ':').collect();

        if parts.len() < 4 {
            return Err(Error::AuthorizationInvalid);
        }

        let pid: u32 = field_parse("pid", parts[1])?;
        let port: u16 = field_parse("port", parts[2])?;
        let password = parts[3].to_string();

        if password.is_empty() {
            return Err(Error::AuthorizationInvalid);
        }

        if port == 0 {
            return Err(Error::AuthorizationInvalid);
        }

        Ok(Self { password, pid, port, region: String::new(), username: String::from("riot") })
    }

    #[must_use]
    pub fn address_http(&self) -> String {
        assert!(self.port > 0);

        let address = format!("https://127.0.0.1:{}", self.port);

        assert!(address.starts_with("https://"));

        address
    }

    #[must_use]
    pub fn address_websocket(&self) -> String {
        assert!(self.port > 0);

        let address = format!("wss://127.0.0.1:{}", self.port);

        assert!(address.starts_with("wss://"));

        address
    }

    #[must_use]
    pub fn credential(&self) -> String {
        assert_ne!(self.username, "");
        assert_ne!(self.password, "");

        STANDARD.encode(format!("{}:{}", self.username, self.password))
    }
}

fn field_parse<T: std::str::FromStr>(field: &'static str, value: &str) -> Result<T, Error> {
    value
        .parse::<T>()
        .map_err(|_| Error::AuthorizationFieldInvalid { field, value: value.to_string() })
}
