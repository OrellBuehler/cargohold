use cargohold_contracts::{Document, Error, Value, json};

#[derive(Debug)]
pub(crate) struct Failure {
    pub code: String,
    pub command: Option<String>,
    pub details: Document,
    pub help: Option<String>,
    pub is_usage: bool,
    pub message: String,
}

impl Failure {
    pub fn usage(code: &str, message: String) -> Box<Self> {
        Box::new(Self {
            code: code.into(),
            command: None,
            details: Document::new(),
            help: None,
            is_usage: true,
            message,
        })
    }

    pub fn new(code: &str, message: String) -> Box<Self> {
        let mut failure = Self::usage(code, message);
        failure.is_usage = false;
        failure
    }

    pub fn of_command(mut self: Box<Self>, command: &str) -> Box<Self> {
        self.command = Some(command.into());
        self
    }

    pub fn detail(mut self: Box<Self>, name: &str, value: Value) -> Box<Self> {
        self.details.insert(name.into(), value);
        self
    }

    pub fn with_help(mut self: Box<Self>, help: String) -> Box<Self> {
        self.help = Some(help);
        self
    }

    pub fn print(&self, is_json: bool) {
        let is_help = self.code == "commander.help";
        if !is_help && (self.is_usage || !is_json) {
            eprintln!("{}", self.message);
        }
        if let Some(help) = &self.help {
            let separator = if is_help { "" } else { "\n" };
            eprint!("{separator}{help}");
        }
        if is_json {
            println!("{}", self.to_json());
        }
    }

    pub fn to_json(&self) -> Value {
        let mut error = json!({ "code": self.code, "message": self.message });
        if let Some(error) = error.as_object_mut() {
            error.extend(self.details.clone());
        }
        let mut answer = Document::new();
        if let Some(command) = &self.command {
            answer.insert("command".into(), command.as_str().into());
        }
        answer.insert("error".into(), error);
        answer.insert("success".into(), false.into());
        answer.into()
    }
}

impl From<Error> for Box<Failure> {
    fn from(error: Error) -> Self {
        let code = error.data.as_ref().and_then(|data| data["code"].as_str());
        Failure::new(code.unwrap_or("COMMAND_FAILED"), error.message.clone())
    }
}
