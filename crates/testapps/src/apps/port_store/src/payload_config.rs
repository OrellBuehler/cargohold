use std::env;

use cargohold::{
    AdminConfig, AutoRun, AutoRunCron, Cms, Collection, Config, Count, Create, Jobs, LocalApi,
    Result, Schedule, Task, document, js::log, number, postgres, richtext::lexical, text,
};

use crate::apps::port_store::src::{collections, endpoints, jobs};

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
        .cors([])
        .db(postgres(env::var("DATABASE_URL").unwrap_or_default()))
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
