use std::ffi::OsStr;
use std::fs;

use sysinfo::{Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tokio::sync::watch;
use tokio::task;
use tokio::time::{Duration, sleep};

use crate::authorization::Authorization;
use crate::connector::Config;
use crate::error::Error;

pub(crate) async fn search(
    config: &Config,
    shutdown: &mut watch::Receiver<bool>,
) -> Result<Authorization, Error> {
    assert!(config.search_attempts_max > 0);
    assert!(config.search_interval_ms > 0);

    let mut system = System::new();

    for _attempt in 0..config.search_attempts_max {
        if *shutdown.borrow_and_update() {
            return Err(Error::Cancelled);
        }

        let name = config.process_name.clone();

        let (returned, discovered) = task::spawn_blocking(move || {
            let kind = ProcessRefreshKind::nothing()
                .with_cmd(UpdateKind::Always)
                .with_exe(UpdateKind::Always);

            system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);

            let discovered = system
                .processes()
                .values()
                .find(|process| process.name() == OsStr::new(&name))
                .and_then(discover);

            (system, discovered)
        })
        .await
        .expect("the process search task panicked");

        system = returned;

        if let Some(authorization) = discovered {
            assert!(authorization.port > 0);
            assert_ne!(authorization.password, "");

            return Ok(authorization);
        }

        tokio::select! {
            _ = shutdown.changed() => return Err(Error::Cancelled),
            () = sleep(Duration::from_millis(config.search_interval_ms)) => {}
        }
    }

    Err(Error::ProcessNotFound {
        attempts: config.search_attempts_max,
        process: config.process_name.clone(),
    })
}

fn discover(process: &Process) -> Option<Authorization> {
    discover_arguments(process).or_else(|| discover_lockfile(process))
}

fn discover_arguments(process: &Process) -> Option<Authorization> {
    let arguments: Vec<String> =
        process.cmd().iter().map(|argument| argument.to_string_lossy().into_owned()).collect();

    if arguments.is_empty() {
        return None;
    }

    let authorization = Authorization::from_arguments(&arguments).ok()?;

    assert!(authorization.port > 0);

    Some(authorization)
}

fn discover_lockfile(process: &Process) -> Option<Authorization> {
    let executable = process.exe()?;
    let lockfile = executable.parent()?.join("lockfile");
    let content = fs::read_to_string(lockfile).ok()?;
    let authorization = Authorization::from_lockfile(&content).ok()?;

    assert!(authorization.port > 0);

    Some(authorization)
}
