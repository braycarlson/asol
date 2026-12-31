use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};

use serde::Deserialize;
use serde_json::Value;
use tokio::sync::{mpsc, watch};
use tokio::time::{Duration, MissedTickBehavior, interval, sleep};

use crate::client::Client;
use crate::error::Error;
use crate::event::{Event, EventKind, Message};
use crate::process;
use crate::websocket::{Received, WebSocket};

const EVENT_API: &str = "OnJsonApiEvent";
const EVENT_CAPACITY: usize = 256;
const LOGIN_URI: &str = "/lol-login/v1/session";
const READY_URI: &str = "/riotclient/region-locale";
const REGISTRATION_COUNT_MAX: usize = 1024;

#[derive(Clone, Debug)]
pub struct Config {
    pub login_attempts_max: u32,
    pub poll_interval_ms: u64,
    pub process_name: String,
    pub ready_attempts_max: u32,
    pub reconnect_delay_ms_max: u64,
    pub reconnect_delay_ms_min: u64,
    pub request_timeout_ms: u64,
    pub search_attempts_max: u32,
    pub search_interval_ms: u64,
    pub websocket_ping_interval_ms: u64,
    pub websocket_timeout_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            login_attempts_max: 300,
            poll_interval_ms: 1000,
            process_name: String::from("LeagueClientUx.exe"),
            ready_attempts_max: 300,
            reconnect_delay_ms_max: 30000,
            reconnect_delay_ms_min: 1000,
            request_timeout_ms: 10000,
            search_attempts_max: 30,
            search_interval_ms: 1000,
            websocket_ping_interval_ms: 15000,
            websocket_timeout_ms: 40000,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Login {
    pub account_id: i64,
    pub connected: bool,
    pub state: String,
    pub summoner_id: i64,
}

impl Login {
    #[must_use]
    pub fn is_ready(&self) -> bool {
        if !self.connected {
            return false;
        }

        if !self.state.eq_ignore_ascii_case("succeeded") {
            return false;
        }

        self.account_id > 0 && self.summoner_id > 0
    }
}

pub struct Connector {
    client: RwLock<Option<Client>>,
    config: Config,
    registrations: Mutex<HashMap<String, HashSet<EventKind>>>,
    running: AtomicBool,
    sender: mpsc::Sender<Event>,
    shutdown: watch::Sender<bool>,
    version: watch::Sender<u64>,
}

impl Connector {
    #[must_use]
    pub fn new(config: Config) -> (Self, mpsc::Receiver<Event>) {
        assert!(config.login_attempts_max > 0);
        assert!(config.poll_interval_ms > 0);
        assert_ne!(config.process_name, "");
        assert!(config.ready_attempts_max > 0);
        assert!(config.reconnect_delay_ms_min > 0);
        assert!(config.reconnect_delay_ms_max >= config.reconnect_delay_ms_min);
        assert!(config.request_timeout_ms > 0);
        assert!(config.search_attempts_max > 0);
        assert!(config.search_interval_ms > 0);
        assert!(config.websocket_ping_interval_ms > 0);
        assert!(config.websocket_timeout_ms > config.websocket_ping_interval_ms);

        let (sender, receiver) = mpsc::channel(EVENT_CAPACITY);
        let (shutdown, _) = watch::channel(false);
        let (version, _) = watch::channel(0);

        let connector = Self {
            client: RwLock::new(None),
            config,
            registrations: Mutex::new(HashMap::new()),
            running: AtomicBool::new(false),
            sender,
            shutdown,
            version,
        };

        (connector, receiver)
    }

    pub fn client(&self) -> Option<Client> {
        self.client.read().expect("the client lock was poisoned").clone()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn on_message(&self, uri: &str, kind: EventKind) {
        assert_ne!(uri, "");
        assert!(uri.starts_with('/'));

        let mut registrations =
            self.registrations.lock().expect("the registration lock was poisoned");

        assert!(registrations.len() < REGISTRATION_COUNT_MAX);

        registrations.entry(uri.to_string()).or_default().insert(kind);

        drop(registrations);

        self.version.send_modify(|version| *version += 1);
    }

    pub fn off_message(&self, uri: &str, kind: EventKind) {
        assert_ne!(uri, "");
        assert!(uri.starts_with('/'));

        let mut registrations =
            self.registrations.lock().expect("the registration lock was poisoned");

        if let Some(kinds) = registrations.get_mut(uri) {
            kinds.remove(&kind);

            if kinds.is_empty() {
                registrations.remove(uri);
            }
        }

        drop(registrations);

        self.version.send_modify(|version| *version += 1);
    }

    pub async fn start(&self) -> Result<(), Error> {
        let running = self.running.swap(true, Ordering::SeqCst);

        if running {
            return Err(Error::AlreadyRunning);
        }

        debug_assert!(self.is_running());

        self.shutdown.send_replace(false);

        let result = self.session().await;

        self.conclude().await;
        self.running.store(false, Ordering::SeqCst);

        result
    }

    pub async fn run(&self) -> Result<(), Error> {
        let running = self.running.swap(true, Ordering::SeqCst);

        if running {
            return Err(Error::AlreadyRunning);
        }

        debug_assert!(self.is_running());

        self.shutdown.send_replace(false);

        let result = self.supervise().await;

        self.running.store(false, Ordering::SeqCst);

        result
    }

    pub fn stop(&self) {
        self.shutdown.send_replace(true);
    }

    async fn supervise(&self) -> Result<(), Error> {
        assert!(self.config.reconnect_delay_ms_max >= self.config.reconnect_delay_ms_min);

        let mut delay_ms = self.config.reconnect_delay_ms_min;

        assert!(self.is_running());

        while self.is_running() {
            let result = self.session().await;

            self.conclude().await;

            if *self.shutdown.subscribe().borrow() {
                return Ok(());
            }

            match result {
                Ok(()) => {
                    delay_ms = self.config.reconnect_delay_ms_min;
                }
                Err(Error::Cancelled) => return Ok(()),
                Err(Error::ChannelClosed) => return Err(Error::ChannelClosed),
                Err(error) => {
                    let failed = self.emit(Event::Failed(error.to_string())).await;

                    if failed.is_err() {
                        return Err(Error::ChannelClosed);
                    }
                }
            }

            if self.pause(delay_ms).await.is_err() {
                return Ok(());
            }

            delay_ms = delay_ms.saturating_mul(2).min(self.config.reconnect_delay_ms_max);
        }

        Ok(())
    }

    async fn session(&self) -> Result<(), Error> {
        self.emit(Event::Searching).await?;

        let mut shutdown = self.shutdown.subscribe();
        let authorization = process::search(&self.config, &mut shutdown).await?;

        assert!(authorization.port > 0);
        assert_ne!(authorization.password, "");

        let client = Client::new(&authorization, self.config.request_timeout_ms)?;

        *self.client.write().expect("the client lock was poisoned") = Some(client.clone());

        self.emit(Event::Opened).await?;
        self.wait_ready(&client).await?;
        self.emit(Event::Ready).await?;
        self.wait_login(&client).await?;
        self.emit(Event::LoggedIn).await?;

        let firehose =
            self.registrations.lock().expect("the registration lock was poisoned").is_empty();

        let mut websocket = WebSocket::connect(&authorization).await?;

        self.listen(&mut websocket, firehose).await
    }

    async fn conclude(&self) {
        *self.client.write().expect("the client lock was poisoned") = None;

        let mut shutdown = self.shutdown.subscribe();

        if *shutdown.borrow_and_update() {
            return;
        }

        tokio::select! {
            _ = shutdown.changed() => {}
            _ = self.sender.send(Event::Closed) => {}
        }
    }

    async fn wait_ready(&self, client: &Client) -> Result<(), Error> {
        let attempts = self.config.ready_attempts_max;

        assert!(attempts > 0);
        assert!(self.config.poll_interval_ms > 0);

        for _attempt in 0..attempts {
            let result = client.get::<Value>(READY_URI).await;

            if result.is_ok() {
                return Ok(());
            }

            self.pause(self.config.poll_interval_ms).await?;
        }

        Err(Error::ReadyTimedOut { attempts })
    }

    async fn wait_login(&self, client: &Client) -> Result<(), Error> {
        let attempts = self.config.login_attempts_max;

        assert!(attempts > 0);
        assert!(self.config.poll_interval_ms > 0);

        for _attempt in 0..attempts {
            let result = client.get::<Login>(LOGIN_URI).await;
            let is_ready = result.is_ok_and(|login| login.is_ready());

            if is_ready {
                return Ok(());
            }

            self.pause(self.config.poll_interval_ms).await?;
        }

        Err(Error::LoginTimedOut { attempts })
    }

    async fn listen(&self, websocket: &mut WebSocket, firehose: bool) -> Result<(), Error> {
        assert!(self.config.websocket_ping_interval_ms > 0);
        assert!(self.config.websocket_timeout_ms > self.config.websocket_ping_interval_ms);

        let mut shutdown = self.shutdown.subscribe();
        let mut version = self.version.subscribe();
        let mut subscribed: Vec<String> = Vec::new();

        self.sync_topics(websocket, &mut subscribed, firehose).await?;

        let timeout = Duration::from_millis(self.config.websocket_timeout_ms);

        let mut ticker = interval(Duration::from_millis(self.config.websocket_ping_interval_ms));

        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);

        assert!(self.is_running());

        while self.is_running() {
            if *shutdown.borrow_and_update() {
                websocket.close().await;

                return Ok(());
            }

            tokio::select! {
                _ = shutdown.changed() => {
                    websocket.close().await;

                    return Ok(());
                }
                _ = version.changed() => {
                    self.sync_topics(websocket, &mut subscribed, firehose).await?;
                }
                _ = ticker.tick() => {
                    let idle = websocket.idle();

                    if idle > timeout {
                        let idle_ms = u64::try_from(idle.as_millis()).unwrap_or(u64::MAX);

                        return Err(Error::WebSocketTimedOut { idle_ms });
                    }

                    websocket.ping().await?;
                }
                received = websocket.read() => {
                    let Received::Message(message) = received? else {
                        return Ok(());
                    };

                    if self.is_accepted(&message) {
                        self.emit(Event::Message(message)).await?;
                    }
                }
            }
        }

        Ok(())
    }

    async fn sync_topics(
        &self,
        websocket: &mut WebSocket,
        subscribed: &mut Vec<String>,
        firehose: bool,
    ) -> Result<(), Error> {
        if firehose {
            if subscribed.is_empty() {
                websocket.subscribe(EVENT_API).await?;
                subscribed.push(EVENT_API.to_string());
            }

            return Ok(());
        }

        let mut desired: Vec<String> = {
            let registrations =
                self.registrations.lock().expect("the registration lock was poisoned");

            registrations.keys().map(|uri| topic(uri)).collect()
        };

        desired.sort();
        desired.dedup();

        assert!(subscribed.len() <= REGISTRATION_COUNT_MAX);
        assert!(desired.len() <= REGISTRATION_COUNT_MAX);

        for subscription in &desired {
            if !subscribed.contains(subscription) {
                websocket.subscribe(subscription).await?;
            }
        }

        for subscription in subscribed.iter() {
            if !desired.contains(subscription) {
                websocket.unsubscribe(subscription).await?;
            }
        }

        *subscribed = desired;

        Ok(())
    }

    fn is_accepted(&self, message: &Message) -> bool {
        let registrations = self.registrations.lock().expect("the registration lock was poisoned");

        registrations.is_empty()
            || registrations
                .get(message.uri.as_str())
                .is_some_and(|kinds| kinds.contains(&message.kind))
    }

    async fn pause(&self, interval_ms: u64) -> Result<(), Error> {
        assert!(interval_ms > 0);

        let mut shutdown = self.shutdown.subscribe();

        if *shutdown.borrow_and_update() {
            return Err(Error::Cancelled);
        }

        tokio::select! {
            _ = shutdown.changed() => Err(Error::Cancelled),
            () = sleep(Duration::from_millis(interval_ms)) => Ok(()),
        }
    }

    async fn emit(&self, event: Event) -> Result<(), Error> {
        if let Event::Failed(reason) = &event {
            assert_ne!(reason, "");
        }

        let mut shutdown = self.shutdown.subscribe();

        if *shutdown.borrow_and_update() {
            return Err(Error::Cancelled);
        }

        tokio::select! {
            _ = shutdown.changed() => Err(Error::Cancelled),
            result = self.sender.send(event) => result.map_err(|_| Error::ChannelClosed),
        }
    }
}

#[must_use]
pub fn topic(uri: &str) -> String {
    assert!(uri.starts_with('/'));

    let topic = format!("{}{}", EVENT_API, uri.replace('/', "_"));

    assert!(topic.starts_with(EVENT_API));

    topic
}
