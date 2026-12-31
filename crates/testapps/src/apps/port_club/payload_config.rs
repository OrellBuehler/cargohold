use std::env;

use cargohold::{
    AdminConfig, AutoRun, AutoRunCron, Block, Config, Endpoint, JobAccess, Jobs, Localization,
    Plugin, Req, Schedule, Task, TypescriptConfig, Workflow, email,
    js::{Header, Js},
    number,
    plugins::redirects::{RedirectsOptions, redirects_plugin},
    postgres,
    richtext::lexical,
    text,
};

use crate::apps::port_club::{
    collections,
    collections::shop,
    endpoints::{feeds, health, members, stats},
    globals::notice,
    jobs,
    lib::faults,
    plugins,
};

fn quote() -> Block {
    Block::new("quote").field(text("text"))
}

fn map() -> Block {
    Block::new("map").field(text("place"))
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .block(quote())
        .block(map())
        .collection(collections::users())
        .collection(collections::teams())
        .collection(collections::events())
        .collection(collections::news())
        .collection(collections::audit_log())
        .collection(shop::goods())
        .collection(shop::numbers_collection())
        .collection(shop::orders())
        .cookie_prefix("club")
        .db(postgres(env::var("DATABASE_URL").unwrap_or_default()))
        .editor(lexical())
        .endpoint(Endpoint::get("/feed.xml", feeds::feed))
        .endpoint(members::search())
        .endpoint(health::health())
        .endpoint(health::fault())
        .endpoint(stats::rights())
        .endpoint(stats::settings())
        .endpoint(stats::titles())
        .endpoint(stats::totals())
        .global(notice::notice())
        .after_error(faults::remember_error)
        .jobs(
            Jobs::new()
                .access(JobAccess::new().run(|req: Req| {
                    req.user.is_some()
                        || req
                            .headers
                            .header("authorization")
                            .is(format!("Bearer {}", env::var("CRON_SECRET").ok().to_text()))
                }))
                .auto_run(AutoRun::Crons(vec![
                    AutoRunCron::new().cron("*/5 * * * *").queue("nightly"),
                ]))
                .delete_job_on_complete(true)
                .tasks([
                    Task::new("remindMembers")
                        .handler(jobs::remind_members_handler)
                        .input_schema([number("days")])
                        .output_schema([number("sent")])
                        .retries(2)
                        .schedule([Schedule::new("0 6 * * *", "nightly")
                            .after_schedule(jobs::remind_members_after_schedule)]),
                    Task::new("cleanUp")
                        .handler(jobs::clean_up_handler)
                        .output_schema([number("deleted")]),
                    Task::new("noteGood")
                        .handler(jobs::note_good_handler)
                        .input_schema([text("name").required()]),
                ])
                .workflows([Workflow::new("report")
                    .handler(jobs::report_handler)
                    .input_schema([email("to").required()])]),
        )
        .localization(Localization::new(vec!["de".into(), "en".into()], "de").fallback(true))
        .plugin(redirects_plugin(
            RedirectsOptions::new().collections(["news"]),
        ))
        .plugin(Plugin::new(plugins::plugin))
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
