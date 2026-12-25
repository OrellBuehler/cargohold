mod answers;
mod arguments;

use std::{any::Any, collections::BTreeMap, fmt, fs, path::Path, sync::Arc};

use cargohold_contracts::{
    Access, AccessArgs, AdminAccessArgs, AfterChangeArgs, AfterDeleteArgs, AfterForgotPasswordArgs,
    AfterLogoutArgs, AfterMeArgs, AfterRefreshArgs, BaseFilterArgs, BeforeChangeArgs,
    BeforeDeleteArgs, BeforeValidateArgs, Cms, CmsParts, ConditionArgs, Config, DatabaseAdapter,
    DefaultValueArgs, Document, Error, FieldAccessArgs, FieldHookArgs, FieldHookOutput,
    FilterOptionsArgs, Function, GlobalAfterChangeArgs, GlobalBeforeValidateArgs,
    GlobalReadHookArgs, HiddenArgs, I18n, KvAdapter, LoginHookArgs, Memory, Operations,
    ReadHookArgs, Req, Response, Result, SlugifyArgs, SyncFunction, UrlArgs, ValidateArgs,
    Validity, Value, Where, functions_in,
};
use http::HeaderMap;
use serde::Deserialize;

use crate::{
    answers::{Answer, Outcome},
    arguments::{Arguments, Read},
};

#[derive(Debug, Deserialize)]
struct Recording {
    function: String,
    args: Vec<Value>,
    after: Option<Vec<Value>>,
    body: Option<String>,
    result: Option<Value>,
    error: Option<Failure>,
    at: String,
}

#[derive(Debug, Deserialize)]
struct Failure {
    message: String,
    #[serde(default)]
    name: String,
}

pub struct Report {
    pub functions: BTreeMap<String, Checked>,
}

#[derive(Clone, Debug, Default)]
pub struct Checked {
    pub same: usize,
    pub different: Vec<String>,
    pub not_ported: Option<String>,
}

pub async fn replay(config: Config, recordings: &Path) -> Result<Report> {
    let functions: BTreeMap<String, Box<dyn Any>> = functions_in(&config)?.into_iter().collect();
    let cms = cms(config).await?;
    let text = fs::read_to_string(recordings)
        .map_err(|error| Error::internal(format!("{}: {error}", recordings.display())))?;
    let mut checked: BTreeMap<String, Checked> = BTreeMap::new();
    for line in text.lines() {
        let recording: Recording = serde_json::from_str(line)?;
        let own = checked.entry(recording.function.clone()).or_default();
        let Some(function) = functions.get(&recording.function) else {
            own.not_ported = Some("the ported app has no function at this place".into());
            continue;
        };
        match call(&**function, &cms, &recording).await {
            Outcome::Same => own.same += 1,
            Outcome::Different(difference) => own.different.push(difference),
            Outcome::NotPorted(reason) => own.not_ported = Some(reason),
        }
    }
    Ok(Report { functions: checked })
}

async fn cms(config: Config) -> Result<Cms> {
    let (config, _) = cargohold_app::sanitize(config).await?;
    let config = Arc::new(config);
    let db = DatabaseAdapter::connect(&Memory, config.clone()).await?;
    Ok(Cms::new(CmsParts {
        config,
        kv: KvAdapter::connect(&Memory, db.clone()).await?,
        db,
        email: None,
        operations: Operations::default(),
    }))
}

macro_rules! functions {
    (
        $function:ident, $arguments:ident;
        async { $($args:ty => $output:ty;)+ }
        sync { $($sync_args:ty => $sync_output:ty;)+ }
    ) => {
        $(
            if let Some(function) = $function.downcast_ref::<Function<$args, $output>>() {
                return match <$args>::read(&$arguments) {
                    Some(args) => <$output>::compare(function.call(args).await, &$arguments),
                    None => incomplete(),
                };
            }
        )+
        $(
            if let Some(function) =
                $function.downcast_ref::<SyncFunction<$sync_args, $sync_output>>()
            {
                return match <$sync_args>::read(&$arguments) {
                    Some(args) => <$sync_output>::compare(Ok(function.call(args)), &$arguments),
                    None => incomplete(),
                };
            }
        )+
    };
}

async fn call(function: &dyn Any, cms: &Cms, recording: &Recording) -> Outcome {
    let arguments = Arguments::new(cms, recording);
    functions! {
        function, arguments;
        async {
        AccessArgs => Access;
        AdminAccessArgs => bool;
        AfterChangeArgs => Option<Document>;
        AfterDeleteArgs => Option<Document>;
        AfterForgotPasswordArgs => ();
        AfterLogoutArgs => ();
        AfterMeArgs => ();
        AfterRefreshArgs => ();
        BaseFilterArgs => Option<Where>;
        BeforeChangeArgs => Option<Document>;
        BeforeDeleteArgs => ();
        BeforeValidateArgs => Option<Document>;
        DefaultValueArgs => Option<Value>;
        FieldAccessArgs => bool;
        FieldHookArgs => FieldHookOutput;
        FilterOptionsArgs => Access;
        GlobalAfterChangeArgs => Option<Document>;
        GlobalBeforeValidateArgs => Option<Document>;
        GlobalReadHookArgs => Option<Document>;
        LoginHookArgs => Option<Document>;
        ReadHookArgs => Option<Document>;
        Req => Response;
        SlugifyArgs => Option<String>;
        UrlArgs => Option<String>;
        ValidateArgs => Validity;
        }
        sync {
        ConditionArgs => bool;
        Document => Option<String>;
        HeaderMap => HeaderMap;
        HiddenArgs => bool;
        I18n => String;
        }
    }
    Outcome::NotPorted("recordings of this kind of function are not supported yet".into())
}

fn incomplete() -> Outcome {
    Outcome::NotPorted("the recording lacks an argument".into())
}

impl Report {
    pub fn differences(&self) -> usize {
        self.functions.values().map(|one| one.different.len()).sum()
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let same = self.functions.values().filter(|one| one.same > 0);
        writeln!(
            f,
            "{} functions, {} of them give the same answers, {} calls differ",
            self.functions.len(),
            same.filter(|one| one.different.is_empty()).count(),
            self.differences(),
        )?;
        for (name, one) in &self.functions {
            if let Some(reason) = &one.not_ported {
                writeln!(f, "- {name}: {reason}")?;
            }
            if let Some(first) = one.different.first() {
                writeln!(
                    f,
                    "- {name}, {} calls differ:\n{first}",
                    one.different.len()
                )?;
            }
        }
        Ok(())
    }
}
