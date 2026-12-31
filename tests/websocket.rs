use asol::{EventKind, parse_event};
use serde_json::Value;

#[test]
fn parse_event_accepts_each_kind() {
    for (name, kind) in [
        ("Create", EventKind::Create),
        ("Delete", EventKind::Delete),
        ("Update", EventKind::Update),
    ] {
        let text = format!(
            "[8,\"OnJsonApiEvent\",{{\"data\":1,\"eventType\":\"{name}\",\"uri\":\"/a/b\"}}]"
        );

        let message = parse_event(&text).expect("the event should parse");

        assert_eq!(message.kind, kind);
        assert_eq!(message.uri, "/a/b");
        assert_eq!(message.data, Value::from(1));
    }
}

#[test]
fn parse_event_accepts_scoped_topics() {
    let text = concat!(
        "[8,\"OnJsonApiEvent_lol-gameflow_v1_gameflow-phase\",",
        "{\"data\":null,\"eventType\":\"Update\",",
        "\"uri\":\"/lol-gameflow/v1/gameflow-phase\"}]"
    );
    let message = parse_event(text).expect("the event should parse");

    assert_eq!(message.uri, "/lol-gameflow/v1/gameflow-phase");
    assert_eq!(message.data, Value::Null);
}

#[test]
fn parse_event_rejects_invalid_frames() {
    assert!(parse_event("").is_none());
    assert!(parse_event("not json").is_none());
    assert!(parse_event("{}").is_none());
    assert!(parse_event("[8,\"OnJsonApiEvent\"]").is_none());
    assert!(parse_event("[3,\"OnJsonApiEvent\",{}]").is_none());
    assert!(parse_event("[8,\"OnJsonApiEvent\",{\"data\":1}]").is_none());
}

#[test]
fn parse_event_rejects_unknown_event_types() {
    let text = "[8,\"OnJsonApiEvent\",{\"data\":1,\"eventType\":\"Upsert\",\"uri\":\"/a\"}]";

    assert!(parse_event(text).is_none());
}
