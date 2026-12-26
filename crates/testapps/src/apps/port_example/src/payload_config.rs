use std::{env, time::Duration};

use cargohold::{
    Config, Document, Error, Global, Jobs, LocalApi, Result, Task, TaskArgs, TaskOutput,
    UpdateById, array, checkbox, email,
    js::{Assign, Fetch, Js, Prop, fetch},
    number, postgres,
    richtext::lexical,
    sql::postgres_unaccent,
    text,
};

use crate::apps::port_example::src::{
    collections::{customers, orders, posts, projects, users},
    endpoints::{download_orders, import_orders, members, paid, revenue, search, small, subscribe},
};

fn settings() -> Global {
    Global::new("settings")
        .field(checkbox("sendsEmails"))
        .field(array("senders").field(email("address")))
}

async fn sync_handler(args: TaskArgs) -> Result<TaskOutput> {
    let answer = fetch(
        Fetch::new(format!(
            "{}/orders/{}",
            env::var("STOCK_URL").ok().to_text(),
            args.input.prop("order").to_text()
        ))
        .set(
            "Authorization",
            format!("Bearer {}", env::var("STOCK_KEY").ok().to_text()),
        )
        .timeout(5000),
    )
    .await?;
    if !answer.is_ok() {
        return Err(Error::internal(format!(
            "The stock answered with {}: {}",
            answer.status,
            answer.text()
        ))
        .with_name("Error"));
    }
    let source = answer.json()?;
    args.req
        .cms
        .update_by_id(
            UpdateById::new(
                "orders",
                args.input.prop("order").to_id(),
                Document::new().with("state", source.prop("state")),
            )
            .req(&args.req),
        )
        .await?;
    Ok(Document::new().with("state", source.prop("state")))
}

pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(customers::customers())
        .collection(orders::orders())
        .collection(posts::posts())
        .collection(projects::projects())
        .db(postgres(env::var("DATABASE_URL").unwrap_or_default())
            .idle_timeout(Duration::from_millis(30000))
            .max_connections(20)
            .create_database(false)
            .extension("unaccent")
            .read_replicas_after_write_interval(Duration::from_millis(5000))
            .schema_name("shop")
            .transactions(false)
            .read_replica(env::var("DATABASE_REPLICA_URL").unwrap_or_default())
            .operator_handler(postgres_unaccent()))
        .editor(lexical())
        .endpoint(small::contact())
        .endpoint(download_orders::download_orders())
        .endpoint(small::echo())
        .endpoint(small::home())
        .endpoint(import_orders::import_orders())
        .endpoint(members::invite_member())
        .endpoint(small::latest())
        .endpoint(paid::paid())
        .endpoint(revenue::revenue())
        .endpoint(search::search())
        .endpoint(members::show_member())
        .endpoint(subscribe::subscribe())
        .global(settings())
        .jobs(
            Jobs::new().tasks([Task::new("sync")
                .handler(sync_handler)
                .input_schema([number("order").required()])
                .output_schema([text("state")])]),
        )
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
}
