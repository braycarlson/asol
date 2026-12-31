use std::sync::Arc;

use asol::{Config, Connector, Event, EventKind};

#[tokio::main]
async fn main() {
    let (connector, mut receiver) = Connector::new(Config::default());
    let connector = Arc::new(connector);

    connector.on_message("/lol-champ-select/v1/session", EventKind::Update);
    connector.on_message("/lol-gameflow/v1/gameflow-phase", EventKind::Update);

    let runner = Arc::clone(&connector);

    let session = tokio::spawn(async move { runner.start().await });

    let mut is_open = true;

    while is_open {
        let Some(event) = receiver.recv().await else {
            break;
        };

        match &event {
            Event::Message(message) => {
                println!("{} {:?}: {}", message.uri, message.kind, message.data);
            }
            other => println!("{other:?}"),
        }

        is_open = !matches!(event, Event::Closed);
    }

    match session.await {
        Ok(Ok(())) => println!("the session ended"),
        Ok(Err(error)) => println!("{error}"),
        Err(error) => println!("{error}"),
    }
}
