use asol::{Authorization, Error};

#[test]
fn from_arguments_parses_flags() {
    let arguments = vec![
        String::from("C:/Riot Games/League of Legends/LeagueClientUx.exe"),
        String::from("--remoting-auth-token=secret"),
        String::from("--app-port=52400"),
        String::from("--app-pid=18480"),
        String::from("--region=NA"),
    ];

    let authorization =
        Authorization::from_arguments(&arguments).expect("the arguments should parse");

    assert_eq!(authorization.password, "secret");
    assert_eq!(authorization.pid, 18480);
    assert_eq!(authorization.port, 52400);
    assert_eq!(authorization.region, "NA");
    assert_eq!(authorization.username, "riot");
}

#[test]
fn from_arguments_strips_quotes() {
    let arguments =
        vec![String::from("\"--remoting-auth-token=secret\""), String::from("\"--app-port=1\"")];

    let authorization =
        Authorization::from_arguments(&arguments).expect("the arguments should parse");

    assert_eq!(authorization.password, "secret");
    assert_eq!(authorization.port, 1);
}

#[test]
fn from_arguments_rejects_missing_token() {
    let arguments = vec![String::from("--app-port=52400")];
    let result = Authorization::from_arguments(&arguments);

    assert!(matches!(result, Err(Error::AuthorizationInvalid)));
}

#[test]
fn from_arguments_rejects_missing_port() {
    let arguments = vec![String::from("--remoting-auth-token=secret")];
    let result = Authorization::from_arguments(&arguments);

    assert!(matches!(result, Err(Error::AuthorizationInvalid)));
}

#[test]
fn from_arguments_rejects_malformed_port() {
    let arguments =
        vec![String::from("--remoting-auth-token=secret"), String::from("--app-port=abc")];

    let result = Authorization::from_arguments(&arguments);

    assert!(matches!(result, Err(Error::AuthorizationFieldInvalid { field: "app-port", .. })));
}

#[test]
fn from_lockfile_parses_fields() {
    let content = "LeagueClient:18480:52400:secret:https";

    let authorization = Authorization::from_lockfile(content).expect("the lockfile should parse");

    assert_eq!(authorization.password, "secret");
    assert_eq!(authorization.pid, 18480);
    assert_eq!(authorization.port, 52400);
    assert_eq!(authorization.username, "riot");
}

#[test]
fn from_lockfile_trims_whitespace() {
    let content = "LeagueClient:18480:52400:secret:https\n";

    let authorization = Authorization::from_lockfile(content).expect("the lockfile should parse");

    assert_eq!(authorization.port, 52400);
}

#[test]
fn from_lockfile_rejects_invalid_content() {
    assert!(Authorization::from_lockfile("").is_err());
    assert!(Authorization::from_lockfile("   \n").is_err());
    assert!(Authorization::from_lockfile("LeagueClient:18480").is_err());
    assert!(Authorization::from_lockfile("LeagueClient:18480:0:secret:https").is_err());
    assert!(Authorization::from_lockfile("LeagueClient:18480:52400::https").is_err());
}

#[test]
fn from_lockfile_rejects_malformed_pid() {
    let result = Authorization::from_lockfile("LeagueClient:abc:52400:secret:https");

    assert!(matches!(result, Err(Error::AuthorizationFieldInvalid { field: "pid", .. })));
}

#[test]
fn from_lockfile_rejects_malformed_port() {
    let result = Authorization::from_lockfile("LeagueClient:18480:xyz:secret:https");

    assert!(matches!(result, Err(Error::AuthorizationFieldInvalid { field: "port", .. })));
}

#[test]
fn credential_encodes_username_and_password() {
    let authorization = Authorization {
        password: String::from("secret"),
        pid: 1,
        port: 1,
        region: String::new(),
        username: String::from("riot"),
    };

    assert_eq!(authorization.credential(), "cmlvdDpzZWNyZXQ=");
}
