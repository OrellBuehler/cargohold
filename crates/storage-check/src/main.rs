mod config;
mod handlers;
mod schema;
mod serve;

use std::{env, fs, process::ExitCode};

use cargohold_contracts::{Error, Result, Value};

const USAGE: &str = "cargohold-storage-check <command>

  schema <file>...   compare the tables that Payload and Cargohold build for the same app
  serve              answer database calls from standard input, one JSON object per line";

fn compare(files: &[String]) -> Result<bool> {
    let mut is_same = true;
    for file in files {
        let dump: Value = serde_json::from_slice(
            &fs::read(file).map_err(|error| Error::internal(error.to_string()))?,
        )?;
        let differences = schema::compare(&dump).unwrap_or_else(|error| vec![error.to_string()]);
        if differences.is_empty() {
            println!("same      {file}");
        } else {
            is_same = false;
            println!("different {file}");
            for difference in differences {
                println!("    {difference}");
            }
        }
    }
    Ok(is_same)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let result = match arguments.split_first() {
        Some((command, files)) if command == "schema" => compare(files),
        Some((command, _)) if command == "serve" => serve::serve().map(|()| true),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
