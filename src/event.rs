use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum EventKind {
    Create,
    Delete,
    Update,
}

impl EventKind {
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Create" => Some(Self::Create),
            "Delete" => Some(Self::Delete),
            "Update" => Some(Self::Update),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Message {
    pub data: Value,
    pub kind: EventKind,
    pub uri: String,
}

#[derive(Clone, Debug)]
pub enum Event {
    Closed,
    Failed(String),
    LoggedIn,
    Message(Message),
    Opened,
    Ready,
    Searching,
}
