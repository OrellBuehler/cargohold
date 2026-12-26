mod builtin;
mod create;
mod data;
mod env;
mod failure;
mod help;
mod options;
mod panel;
#[cfg(feature = "port")]
mod port;
mod prompt;
mod suggest;
mod tool;

use std::{io::Write, sync::Arc};

use async_trait::async_trait;
use cargohold_contracts::{
    Command, CommandArgs, CommandOutput, CommandRuntime, Document, Error, Function, Result, Value,
    db::{DatabaseAdapter, Migrate, MigrationResult, MigrationStatus},
    json,
};
use cargohold_fields::check_schema;
use cargohold_services::on_schedule;
use indexmap::IndexMap;

pub use crate::{
    builtin::write_output,
    env::load_env,
    panel::Panel,
    tool::{WATCHED, run_tool},
};
use crate::{
    failure::Failure,
    help::{command_help, program_help},
    options::{Input, Inputs, Parsed, json_input, parse_arguments, parse_options},
    suggest::similar,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationStep {
    Run,
    Down,
    Fresh,
    Refresh,
    Reset,
}

#[async_trait]
pub trait Project: CommandRuntime {
    fn adapter(&self) -> Arc<dyn DatabaseAdapter>;

    async fn migrate(&self, step: MigrationStep, args: Migrate) -> Result<MigrationResult>;

    async fn migration_status(&self) -> Result<Vec<MigrationStatus>>;
}

#[derive(Clone, Debug)]
pub struct Program {
    pub name: String,
    pub description: String,
    pub commands: IndexMap<String, Command>,
}

struct Entry {
    name: String,
    command: Command,
    inputs: Inputs,
}

enum Step<'a> {
    Print(String),
    Call {
        args: Document,
        entry: &'a Entry,
        schedule: Option<String>,
    },
}

struct Cli<'a> {
    program: &'a Program,
    entries: Vec<Entry>,
    globals: Vec<Input>,
    is_json: bool,
    project: Arc<dyn Project>,
}

fn write(text: &str) {
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}

fn width() -> usize {
    let columns = std::env::var("COLUMNS").ok();
    columns.and_then(|text| text.parse().ok()).unwrap_or(80)
}

fn own_arguments(arguments: &[String]) -> &[String] {
    let end = arguments.iter().position(|argument| argument == "--");
    &arguments[..end.unwrap_or(arguments.len())]
}

fn is_json(arguments: &[String]) -> bool {
    own_arguments(arguments)
        .iter()
        .rev()
        .find_map(|argument| match argument.as_str() {
            "--json" => Some(true),
            "--no-json" => Some(false),
            _ => None,
        })
        .unwrap_or_else(|| std::env::var_os("PAYLOAD_CLI_JSON").is_some())
}

fn builtin_commands(program: &str) -> Result<IndexMap<String, Command>> {
    let mut commands: IndexMap<String, Command> =
        serde_json::from_str(include_str!("commands.json"))?;
    for command in commands.values_mut() {
        for example in &mut command.examples {
            if let Some(rest) = example.strip_prefix("payload ") {
                *example = format!("{program} {rest}");
            }
        }
    }
    Ok(commands)
}

fn check_names(entries: &[Entry]) -> Result<()> {
    let mut known: IndexMap<&str, &str> = IndexMap::new();
    for Entry { name, command, .. } in entries {
        for own in [name].into_iter().chain(&command.aliases) {
            if let Some(other) = known.insert(own, name) {
                return Err(Error::internal(format!(
                    "CLI command '{name}' conflicts with '{other}' through name or alias '{own}'."
                )));
            }
        }
    }
    Ok(())
}

fn refine(name: &str, args: &Value) -> Vec<(String, String)> {
    let has = |field: &str| args.get(field).is_some_and(|value| !value.is_null());
    let mut issues = Vec::new();
    if ["deleteDocuments", "updateDocument"].contains(&name) && !has("id") && !has("where") {
        let message = "Either id or where must be provided.";
        issues.push(("id".into(), message.into()));
    }
    if ["createDocuments", "updateDocument"].contains(&name)
        && has("select")
        && args.get("returning") != Some(&Value::Bool(true))
    {
        let message = "select requires returning to be true.";
        issues.push(("select".into(), message.into()));
    }
    issues
}

fn with_zod_types(schema: &Value) -> Value {
    let object = match schema {
        Value::Array(items) => return items.iter().map(with_zod_types).collect(),
        Value::Object(object) => object,
        schema => return schema.clone(),
    };
    let mut typed: Document = object
        .iter()
        .filter(|(key, _)| *key != "type" || !object.contains_key("anyOf"))
        .map(|(key, value)| (key.clone(), with_zod_types(value)))
        .collect();
    let names = match typed.shift_remove("propertyNames") {
        Some(names) => names,
        None => return typed.into(),
    };
    if let Some(names) = names["enum"].as_array() {
        let value = typed.get("additionalProperties").cloned();
        let names = names.iter().filter_map(Value::as_str);
        let properties: Document = names
            .map(|name| (name.into(), value.clone().unwrap_or_default()))
            .collect();
        typed.insert("properties".into(), properties.into());
        typed.insert("additionalProperties".into(), false.into());
    } else {
        typed.insert("type".into(), "record".into());
    }
    typed.into()
}

fn validate(entry: &Entry, input: Value) -> Result<Document, Box<Failure>> {
    let is_builtin = entry.command.handler.is_none();
    let schema = with_zod_types(&entry.command.schema);
    let checked = check_schema(&schema, Some(&input))?;
    let args = if checked.is_aborted() {
        Value::Null
    } else {
        checked.value.unwrap_or_default()
    };
    let issues = checked.issues.into_iter().map(|issue| {
        let path: Vec<_> = issue.path.iter().map(ToString::to_string).collect();
        (path.join("."), issue.message)
    });
    let mut issues: Vec<_> = issues.collect();
    if is_builtin && args.is_object() {
        issues.extend(refine(&entry.name, &args));
    }
    if issues.is_empty()
        && let Value::Object(args) = args
    {
        return Ok(args);
    }
    let lines: Vec<_> = issues
        .iter()
        .map(|(path, message)| match path.is_empty() {
            true => format!("- {message}"),
            false => format!("- {path}: {message}"),
        })
        .collect();
    let issues: Value = issues
        .iter()
        .map(|(path, message)| json!({ "message": message, "path": path }))
        .collect();
    let message = format!("Invalid command input:\n{}", lines.join("\n"));
    Err(Failure::new("INVALID_INPUT", message)
        .of_command(&entry.name)
        .detail("issues", issues)
        .detail("inputSchema", entry.command.schema.clone()))
}

impl<'a> Cli<'a> {
    fn new(program: &'a Program, project: Arc<dyn Project>, is_json: bool) -> Result<Self> {
        let mut commands = builtin_commands(&program.name)?;
        commands.extend(program.commands.clone());
        for (name, command) in &project.config().commands {
            match command {
                Some(command) => commands.insert(name.clone(), command.clone()),
                None => commands.shift_remove(name),
            };
        }
        let entries = commands
            .into_iter()
            .map(|(name, command)| {
                let inputs = Inputs::new(&name, &command)?;
                Ok(Entry {
                    name,
                    command,
                    inputs,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        check_names(&entries)?;
        let globals = vec![
            Input::option(
                "cron",
                "--cron <expression>",
                "Run the command on a cron schedule.",
            ),
            Input::option(
                "json",
                "--json",
                "Write one JSON response to stdout; send logs to stderr (do not use 2>&1).",
            )
            .hidden(is_json),
            Input::option(
                "json",
                "--no-json",
                "Use human-readable output even when PAYLOAD_CLI_JSON is set.",
            )
            .hidden(!is_json),
        ];
        Ok(Self {
            program,
            entries,
            globals,
            is_json,
            project,
        })
    }

    fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| {
            entry.name == name || entry.command.aliases.iter().any(|alias| alias == name)
        })
    }

    fn help(&self) -> String {
        let commands = self
            .entries
            .iter()
            .map(|entry| (entry.name.as_str(), &entry.command, &entry.inputs));
        program_help(
            &self.program.name,
            &self.program.description,
            &self.globals,
            commands,
            width(),
        )
    }

    fn help_of(&self, entry: &Entry) -> String {
        let Entry {
            name,
            command,
            inputs,
        } = entry;
        command_help(&self.program.name, name, command, inputs, width())
    }

    fn with_help_command(&self, arguments: &[String]) -> Vec<String> {
        let own = own_arguments(arguments);
        if !own.iter().any(|own| own == "--help" || own == "-h") {
            return arguments.to_vec();
        }
        let selected = own.iter().find_map(|own| self.find(own));
        if selected.is_some_and(|entry| entry.name == "help") {
            return arguments.to_vec();
        }
        let modes = own
            .iter()
            .filter(|own| *own == "--json" || *own == "--no-json");
        ["help"]
            .into_iter()
            .chain(selected.map(|entry| entry.name.as_str()))
            .map(String::from)
            .chain(modes.cloned())
            .collect()
    }

    fn unknown_option<'i>(
        &self,
        option: &str,
        inputs: impl IntoIterator<Item = &'i Input>,
    ) -> Box<Failure> {
        let known = inputs
            .into_iter()
            .filter(|input| !input.is_hidden)
            .filter_map(|input| input.long())
            .chain(["--help"]);
        let suggestion = match option.starts_with("--") {
            true => similar(option, known),
            false => String::new(),
        };
        Failure::usage(
            "commander.unknownOption",
            format!("error: unknown option '{option}'{suggestion}"),
        )
    }

    fn unknown_command(&self, name: &str) -> Box<Failure> {
        let known = self.entries.iter().flat_map(|entry| {
            let alias = entry.command.aliases.first();
            [entry.name.as_str()]
                .into_iter()
                .chain(alias.map(String::as_str))
        });
        let suggestion = similar(name, known);
        Failure::usage(
            "commander.unknownCommand",
            format!("error: unknown command '{name}'{suggestion}"),
        )
    }

    fn prepare(&self, arguments: &[String]) -> Result<Step<'_>, Box<Failure>> {
        if arguments.is_empty() {
            return Ok(Step::Print(self.help()));
        }
        let arguments = self.with_help_command(arguments);
        let mut parsed = parse_options(&self.globals, &arguments, true)?;
        let Some(name) = parsed.operands.first() else {
            let failure = match parsed.unknown.first() {
                Some(option) => self.unknown_option(option, &self.globals),
                None => Failure::usage("commander.help", "(outputHelp)".into()),
            };
            return Err(failure.with_help(self.help()));
        };
        let Some(entry) = self.find(name) else {
            return Err(self.unknown_command(name).with_help(self.help()));
        };
        let schedule = parsed.values.shift_remove("cron");
        let operands = parsed.operands.split_off(1);
        let options = &entry.inputs.options;
        let Parsed {
            operands: own,
            unknown,
            mut values,
        } = parse_options(options, &parsed.unknown, false)?;
        if unknown.iter().any(|own| own == "--help" || own == "-h") {
            return Ok(Step::Print(self.help_of(entry)));
        }
        if let Some(option) = unknown.first()
            && !entry.command.allow_unknown_option
        {
            return Err(self.unknown_option(option, options.iter().chain(&self.globals)));
        }
        let operands = [operands, own, unknown].concat();
        let mut input = parse_arguments(&entry.inputs.arguments, &entry.name, &operands)?;
        let base = values.shift_remove("input");
        input.extend(values);
        if let Some(Value::String(base)) = base {
            let Value::Object(mut base) = json_input(&base)? else {
                let message = "error: --input must contain a JSON object";
                return Err(Failure::usage("commander.error", message.into()));
            };
            base.extend(input);
            input = base;
        }
        Ok(Step::Call {
            args: validate(entry, input.into())?,
            entry,
            schedule: schedule.and_then(|value| value.as_str().map(String::from)),
        })
    }

    async fn run(&self, arguments: &[String]) -> Result<u8, Box<Failure>> {
        let (args, entry) = match self.prepare(arguments)? {
            Step::Print(help) => {
                write(&help);
                return Ok(0);
            }
            Step::Call {
                args,
                entry,
                schedule: None,
            } => (args, entry),
            Step::Call {
                args,
                entry,
                schedule: Some(pattern),
            } => {
                let run = || async {
                    if let Err(failure) = self.answer(entry, args.clone()).await {
                        failure.print(self.is_json);
                    }
                };
                on_schedule(&pattern, run).await?;
                return Ok(0);
            }
        };
        self.answer(entry, args).await
    }

    async fn answer(&self, entry: &Entry, args: Document) -> Result<u8, Box<Failure>> {
        let output = self.call(entry, args).await;
        let CommandOutput { exit_code, result } =
            output.map_err(|failure| match failure.command {
                Some(_) => failure,
                None => failure.of_command(&entry.name),
            })?;
        if self.is_json {
            let mut answer = json!({ "command": entry.name });
            if exit_code != 0 {
                answer["exitCode"] = exit_code.into();
            }
            if let Some(result) = result {
                answer["result"] = result;
            }
            answer["success"] = (exit_code == 0).into();
            write(&format!("{answer}\n"));
        }
        Ok(exit_code)
    }

    async fn call(&self, entry: &Entry, args: Document) -> Result<CommandOutput, Box<Failure>> {
        let args = CommandArgs {
            args,
            is_json: self.is_json,
            runtime: self.project.clone(),
        };
        Ok(match &entry.command.handler {
            Some(handler) => Function::call(handler, args).await?,
            None if entry.name == "help" => self.describe(&args)?,
            None => builtin::call(&entry.name, &args, self.project.as_ref()).await?,
        })
    }

    fn describe(&self, args: &CommandArgs) -> Result<CommandOutput, Box<Failure>> {
        let name = args.args.get("command").and_then(Value::as_str);
        let selected = name.filter(|name| !name.is_empty()).map(|name| {
            self.find(name).ok_or_else(|| {
                Failure::new("UNKNOWN_COMMAND", format!("Unknown command '{name}'."))
            })
        });
        let selected = selected.transpose()?;
        if !self.is_json {
            write(&selected.map_or_else(|| self.help(), |entry| self.help_of(entry)));
            return Ok(CommandOutput::default());
        }
        let globals: Value = self
            .globals
            .iter()
            .filter(|input| !input.is_hidden)
            .map(|input| json!({ "description": input.description, "flags": input.flags }))
            .collect();
        let describe = |entry: &Entry| {
            let Command {
                aliases,
                description,
                examples,
                schema,
                ..
            } = &entry.command;
            let mut answer = json!({ "name": entry.name });
            if !aliases.is_empty() {
                answer["aliases"] = json!(aliases);
            }
            answer["description"] = description.as_str().into();
            if !examples.is_empty() {
                answer["examples"] = json!(examples);
            }
            answer["inputSchema"] = schema.clone();
            answer
        };
        let result = match selected {
            Some(entry) => json!({ "command": describe(entry), "globalOptions": globals }),
            None => {
                let commands: Vec<_> = self.entries.iter().map(describe).collect();
                json!({ "commands": commands, "globalOptions": globals })
            }
        };
        Ok(result.into())
    }
}

pub async fn run(program: &Program, project: Arc<dyn Project>, arguments: &[String]) -> u8 {
    let is_json = is_json(arguments);
    let result = match Cli::new(program, project, is_json) {
        Ok(cli) => cli.run(arguments).await,
        Err(error) => Err(error.into()),
    };
    match result {
        Ok(exit_code) => exit_code,
        Err(failure) => {
            failure.print(is_json);
            1
        }
    }
}

pub fn report(error: Error, arguments: &[String]) {
    Box::<Failure>::from(error).print(is_json(arguments));
}

#[cfg(test)]
mod tests;
