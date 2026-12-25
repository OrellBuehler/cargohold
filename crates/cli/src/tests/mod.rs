use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use cargohold_contracts::{
    Cms, Collection, Command, CommandArgs, CommandRuntime, Config, Error, Memory, Result,
    SanitizedConfig, Value,
    db::{DatabaseAdapter, Migrate, MigrationResult, MigrationStatus},
    json,
};
use indexmap::IndexMap;

use crate::{Cli, MigrationStep, Program, Project, Step};

struct Test(Arc<SanitizedConfig>);

#[async_trait]
impl CommandRuntime for Test {
    fn config(&self) -> Arc<SanitizedConfig> {
        self.0.clone()
    }

    async fn cms(&self) -> Result<Cms> {
        Err(Error::internal("not started"))
    }
}

#[async_trait]
impl Project for Test {
    fn adapter(&self) -> Arc<dyn DatabaseAdapter> {
        Arc::new(Memory)
    }

    async fn migrate(&self, _: MigrationStep, _: Migrate) -> Result<MigrationResult> {
        Err(Error::internal("not started"))
    }

    async fn migration_status(&self) -> Result<Vec<MigrationStatus>> {
        Err(Error::internal("not started"))
    }
}

fn program() -> Program {
    Program {
        name: "payload".into(),
        description: "Manage and operate a local Payload project.".into(),
        commands: IndexMap::new(),
    }
}

fn with_cli<T>(
    is_json: bool,
    change: impl FnOnce(Config) -> Config,
    test: impl FnOnce(&Cli) -> T,
) -> Result<T> {
    let config = change(Config::new("secret", Memory).collection(Collection::new("posts")));
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let (config, _) = runtime.block_on(cargohold_app::sanitize(config))?;
    let program = program();
    let cli = Cli::new(&program, Arc::new(Test(Arc::new(config))), is_json)?;
    Ok(test(&cli))
}

#[test]
fn help_equals_payloads() {
    let expected: IndexMap<String, String> =
        serde_json::from_str(include_str!("help.json")).unwrap();
    with_cli(
        false,
        |config| config,
        |cli| {
            assert_eq!(cli.entries.len() + 1, expected.len());
            for (name, expected) in &expected {
                let help = match cli.find(name) {
                    Some(entry) => cli.help_of(entry),
                    None => cli.help(),
                };
                assert_eq!(&help, expected, "{name}");
            }
        },
    )
    .unwrap();
}

#[test]
fn command_lines_are_read_like_payload_does() {
    let expected: Vec<Value> = serde_json::from_str(include_str!("answers.json")).unwrap();
    let mut wrong = Vec::new();
    let check = |cli: &Cli| {
        for expected in &expected {
            let arguments: Vec<String> =
                serde_json::from_value(expected["arguments"].clone()).unwrap();
            let answer = match cli.prepare(&arguments) {
                Ok(Step::Print(help)) => json!({ "help": help }),
                Ok(Step::Call { args, entry, .. }) => {
                    json!({ "answer": { "command": entry.name, "result": args, "success": true } })
                }
                Err(failure) => {
                    let mut answer = json!({ "answer": failure.to_json() });
                    if let Some(error) = answer["answer"]["error"].as_object_mut() {
                        error.shift_remove("inputSchema");
                    }
                    if failure.is_usage {
                        answer["message"] = match &failure.help {
                            Some(help) if failure.code == "commander.help" => {
                                help.trim_end().into()
                            }
                            _ => failure.message.as_str().into(),
                        };
                    }
                    answer
                }
            };
            for part in ["answer", "message"] {
                let (own, theirs) = (answer.get(part), expected.get(part));
                if own != theirs {
                    let show = |value: Option<&Value>| value.map(Value::to_string);
                    wrong.push(format!(
                        "{}\n  Payload: {}\n  Here:    {}",
                        arguments.join(" "),
                        show(theirs).unwrap_or_default(),
                        show(own).unwrap_or_default(),
                    ));
                }
            }
        }
    };
    with_cli(true, |config| config, check).unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_command_repeats_on_a_schedule() {
    let count = Arc::new(AtomicUsize::new(0));
    let runs = count.clone();
    let command = Command::new("Count.").handler(move |_: CommandArgs| {
        runs.fetch_add(1, Ordering::Relaxed);
        async { Err::<(), _>(Error::internal("Expected.")) }
    });
    with_cli(
        true,
        |config| config.command("count", command),
        |cli| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .unwrap();
            let arguments = ["--cron", "* * * * * *", "count"].map(String::from);
            runtime.block_on(async {
                let run = cli.run(&arguments);
                let result = tokio::time::timeout(Duration::from_millis(2500), run).await;
                assert!(result.is_err());
            });
        },
    )
    .unwrap();
    assert!(count.load(Ordering::Relaxed) >= 2);
}
