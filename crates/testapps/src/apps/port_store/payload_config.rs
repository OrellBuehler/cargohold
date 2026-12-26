use std::{env, time::Duration};

use cargohold::{
    AdminConfig, AutoRun, AutoRunCron, Cms, Collection, Config, Cors, Count, Create, Jobs,
    LocalApi, Origins, Result, Schedule, Task, document,
    js::{Js, log},
    mongodb,
    mongodb_options::{Collation, CollationStrength},
    number,
    richtext::lexical,
    text,
};

use crate::apps::port_store::{collections, endpoints, jobs};

async fn on_init(cms: Cms) -> Result<()> {
    let source = cms.count(Count::new("users")).await?;
    if source.total_docs == 0 {
        cms.create(Create::new(
            "users",
            document! {
                "email": "admin@example.com",
                "password": "change-me",
                "role": "admin",
            },
        ))
        .await?;
        log::info("Created the first user");
    }
    Ok(())
}

fn organizations() -> Collection {
    Collection::new("organizations").field(text("name"))
}

fn messages() -> Collection {
    Collection::new("messages").field(text("name"))
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(collections::users())
        .collection(collections::products())
        .collection(collections::orders())
        .collection(collections::memberships())
        .collection(organizations())
        .collection(messages())
        .cors(Cors {
            origins: Origins::List(
                [env::var("WEBSITE_URL").ok().truthy_or("").string()]
                    .into_iter()
                    .flatten()
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<String>>(),
            ),
            headers: Vec::new(),
        })
        .db(mongodb(env::var("DATABASE_URL").unwrap_or_default())
            .auto_pluralization(false)
            .collation(
                Collation::builder()
                    .locale("en")
                    .numeric_ordering(true)
                    .strength(CollationStrength::Secondary)
                    .build(),
            )
            .client_options(|options| {
                options.default_database = Some("store".into());
                options.max_pool_size = Some(20);
                options.server_selection_timeout = Some(Duration::from_millis(5000));
            })
            .fallback_sort(false)
            .join_aggregations(true)
            .transactions(false))
        .editor(lexical())
        .endpoint(endpoints::contact())
        .jobs(
            Jobs::new()
                .tasks([Task::new("remind")
                    .retries(2)
                    .schedule([Schedule::new("0 8 * * *", "daily")])
                    .input_schema([number("days")])
                    .output_schema([number("sent")])
                    .handler(jobs::remind_handler)])
                .auto_run(AutoRun::Crons(vec![
                    AutoRunCron::new().cron("0 * * * *").queue("daily"),
                ])),
        )
        .on_init(on_init)
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
}
