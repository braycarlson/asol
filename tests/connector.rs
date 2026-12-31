use asol::{Login, topic};

#[test]
fn topic_replaces_slashes() {
    assert_eq!(
        topic("/lol-gameflow/v1/gameflow-phase"),
        "OnJsonApiEvent_lol-gameflow_v1_gameflow-phase"
    );
}

#[test]
fn login_requires_every_field() {
    let ready =
        Login { account_id: 1, connected: true, state: String::from("SUCCEEDED"), summoner_id: 1 };

    assert!(ready.is_ready());

    let disconnected = Login { connected: false, ..ready };

    assert!(!disconnected.is_ready());
}

#[test]
fn login_rejects_wrong_state() {
    let login = Login {
        account_id: 1,
        connected: true,
        state: String::from("IN_PROGRESS"),
        summoner_id: 1,
    };

    assert!(!login.is_ready());
}

#[test]
fn login_rejects_missing_identifiers() {
    let login =
        Login { account_id: 0, connected: true, state: String::from("SUCCEEDED"), summoner_id: 0 };

    assert!(!login.is_ready());
}

#[test]
fn login_parses_partial_payloads() {
    let login: Login = serde_json::from_str("{\"connected\":true}").expect("should parse");

    assert!(login.connected);
    assert!(!login.is_ready());
}
