use std::{
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use cargohold::{
    AutoRun, Cms, Command, CommandArgs, Config, Function, Jobs, Program, Start, postgres,
    run_command, start_with,
};

fn config(crons_started: &Arc<AtomicUsize>) -> Config {
    let crons_started = crons_started.clone();
    let crons = Function::new(move |_: Cms| {
        crons_started.fetch_add(1, Ordering::Relaxed);
        Vec::new()
    });
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL points to a Postgres server");
    Config::new("secret", postgres(url)).jobs(Jobs::new().auto_run(AutoRun::Function(crons)))
}

#[test]
fn only_the_server_runs_crons() {
    let crons_started = Arc::new(AtomicUsize::new(0));
    let command = Command::new("Use the app.")
        .handler(|args: CommandArgs| async move { args.cms().await.map(drop) });
    let program = Program {
        name: "app".into(),
        description: "An app.".into(),
        commands: [("use".to_owned(), command)].into_iter().collect(),
    };
    let exit_code = run_command(program, config(&crons_started), &["use".into()]);
    assert_eq!(exit_code, ExitCode::SUCCESS);
    assert_eq!(crons_started.load(Ordering::Relaxed), 0);

    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let config = config(&crons_started);
        let cms = start_with(config, Start::Production).await.unwrap();
        cms.db.disconnect().await.unwrap();
    });
    assert_eq!(crons_started.load(Ordering::Relaxed), 1);
}
