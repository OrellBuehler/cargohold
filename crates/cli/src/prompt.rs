use std::io::{self, IsTerminal, Write};

use cargohold_contracts::{Error, Result, db::Prompt};

#[derive(Debug)]
pub(crate) struct Terminal;

impl Terminal {
    pub fn is_available() -> bool {
        io::stdin().is_terminal() && io::stderr().is_terminal()
    }

    fn ask(question: &str) -> Result<String> {
        eprint!("{question} ");
        io::stderr().flush()?;
        let mut answer = String::new();
        if io::stdin().read_line(&mut answer)? == 0 {
            return Err(Error::internal("The question was not answered."));
        }
        Ok(answer.trim().to_owned())
    }
}

impl Prompt for Terminal {
    fn confirm(&self, question: &str) -> Result<bool> {
        let answer = Self::ask(&format!("{question} (y/N)"))?;
        Ok(["y", "yes"].contains(&answer.to_lowercase().as_str()))
    }

    fn choose(&self, question: &str, answers: &[String]) -> Result<usize> {
        eprintln!("{question}");
        for (index, answer) in answers.iter().enumerate() {
            eprintln!("  {}. {answer}", index + 1);
        }
        loop {
            let answer = Self::ask(&format!("1 to {}:", answers.len()))?;
            match answer.parse::<usize>() {
                Ok(number) if (1..=answers.len()).contains(&number) => return Ok(number - 1),
                _ => {}
            }
        }
    }
}
