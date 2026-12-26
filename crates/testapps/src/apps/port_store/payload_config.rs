use std::{env, time::Duration};

use cargohold::{
    AdminConfig, AutoRun, AutoRunCron, CloudCollection, CloudFile, Cms, Collection, Config, Cors,
    Count, Create, Jobs, LocalApi, Origins, Result, Schedule, Storage, Task, Value, document,
    js::{Js, Prop, every, log, pattern},
    json, mongodb,
    mongodb_options::{Collation, CollationStrength},
    number,
    richtext::lexical,
    storage::{AzureStorage, ClientUpload, ClientUploads, GcsStorage, azure, gcs},
    text,
};

use crate::apps::port_store::{collections, endpoints, endpoints::rates, jobs, utilities::limit};

async fn on_init(cms: Cms) -> Result<()> {
    let source = cms.count(Count::new("users").override_access(true)).await?;
    if source.total_docs == 0 {
        cms.create(
            Create::new(
                "users",
                document! {
                    "email": "admin@example.com",
                    "password": "change-me",
                    "role": "admin",
                },
            )
            .override_access(true),
        )
        .await?;
        log::info("Created the first user");
    }
    Ok(())
}

fn file_url(args: CloudFile) -> Option<String> {
    json!([
        env::var("IMAGE_URL").ok().to_json(),
        args.variant
            .as_ref()
            .map(|size| size.name.as_str())
            .to_json(),
        args.prefix,
        args.filename
    ])
    .list()
    .map(|items| {
        items
            .iter()
            .filter(|item| item.is_truthy())
            .cloned()
            .collect::<Value>()
    })
    .join("/")
    .string()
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
        .collection(collections::images())
        .collection(collections::downloads())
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
                options.default_database =
                    Some(env::var("DATABASE_NAME").ok().truthy_or("store").to_text());
                options.max_pool_size = Some(20);
                options.server_selection_timeout = Some(Duration::from_millis(5000));
            })
            .fallback_sort(false)
            .join_aggregations(true)
            .transactions(false))
        .editor(lexical())
        .endpoint(endpoints::contact())
        .endpoint(rates::rate())
        .endpoint(rates::view())
        .endpoint(rates::sync())
        .endpoint(rates::remind_now())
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
        .storage([
            Storage::from(
                GcsStorage::new(env::var("GCS_BUCKET").unwrap_or_default())
                    .acl(gcs::Acl::Public)
                    .collection(
                        "images",
                        CloudCollection::new()
                            .disable_payload_access_control(true)
                            .file_url(file_url)
                            .prefix("images"),
                    )
                    .config(
                        gcs::GcsConfig::new().credentials(gcs::ServiceAccount::new(
                            env::var("GCS_EMAIL").unwrap_or_default(),
                            env::var("GCS_KEY")
                                .ok()
                                .replaced(pattern!(r"\\n", "g"), "\n")
                                .string()
                                .unwrap_or_default(),
                        )),
                    ),
            ),
            Storage::from(
                AzureStorage::new(
                    "downloads",
                    env::var("AZURE_URL").unwrap_or_default(),
                    env::var("AZURE_CONNECTION").unwrap_or_default(),
                )
                .allow_container_create(false)
                .client_uploads(ClientUploads::new().access(|args: ClientUpload| {
                    args.collection == "downloads" && args.req.user.prop("role").is("admin")
                }))
                .collection("downloads", true)
                .container_access(azure::ContainerAccess::Private),
            ),
        ])
        .after_init(every(60000, limit::timer))
}
