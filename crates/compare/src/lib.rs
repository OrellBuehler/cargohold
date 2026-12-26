mod difference;
mod graphql;
mod reads;
mod writes;

use std::{fs, sync::Arc, time::Duration, time::Instant};

use cargohold_contracts::{
    Command, CommandArgs, CommandOutput, Document, DocumentExt, Error, IdType, Result,
    SanitizedConfig, Value, json,
};
use cargohold_graphql::print_schema;
use cargohold_js::{Fetch, fetch};
use indexmap::IndexMap;
use serde::Deserialize;
use tokio::{sync::Semaphore, task::JoinSet};

use difference::{Difference, Phase, Report, compare};
use graphql::Schema;

const AT_ONCE: usize = 6;
const GRAPHQL_DEPTH: usize = 3;
const VISITOR: &str = "visitor";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Api,
    File,
    Page,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Ask {
    #[serde(default = "get")]
    method: String,
    path: String,
    #[serde(default)]
    body: Option<Value>,
    #[serde(skip)]
    kind: Kind,
}

fn get() -> String {
    "GET".into()
}

impl Ask {
    fn new(method: &str, path: String) -> Self {
        Self {
            method: method.into(),
            path,
            body: None,
            kind: Kind::Api,
        }
    }

    fn get(path: String) -> Self {
        Self::new("GET", path)
    }

    fn page(path: String) -> Self {
        let kind = Kind::Page;
        Self {
            kind,
            ..Self::get(path)
        }
    }

    fn file(path: String) -> Self {
        let kind = Kind::File;
        Self {
            kind,
            ..Self::get(path)
        }
    }

    fn body(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }

    fn group(&self) -> String {
        if let Some(query) = self.body.as_ref().and_then(|body| body["query"].as_str()) {
            let names = query.split(['{', '(', ' ']).filter(|name| !name.is_empty());
            return format!("GraphQL {}", names.take(1).collect::<String>());
        }
        let (path, query) = self.path.split_once('?').unwrap_or((&self.path, ""));
        let parts = path.split('/').map(|part| {
            let is_id = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
            if is_id { ":id" } else { part }
        });
        let own = query
            .split('&')
            .filter_map(|part| match part.split_once('=')? {
                ("sort", path) => Some(format!("sort={}", path.split(',').next()?)),
                (name, _) if name.starts_with("where") => Some(name.to_owned()),
                _ => None,
            });
        let own = own.collect::<Vec<_>>().join("&");
        let own = percent_encoding::percent_decode_str(&own).decode_utf8_lossy();
        let path = parts.collect::<Vec<_>>().join("/");
        match own.is_empty() {
            true => format!("{} {path}", self.method),
            false => format!("{} {path}?{own}", self.method),
        }
    }

    fn describe(&self) -> String {
        match &self.body {
            Some(body) => format!("{} {} {body}", self.method, self.path),
            None => format!("{} {}", self.method, self.path),
        }
    }
}

#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    pub content_type: String,
    pub path: String,
    pub body: Option<Value>,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Deserialize)]
struct Login {
    collection: Option<String>,
    #[serde(flatten)]
    credentials: Document,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Plan {
    ignore: IndexMap<String, String>,
    requests: Vec<Ask>,
    users: IndexMap<String, Login>,
}

#[derive(Debug)]
struct Server {
    base: String,
    cookie: String,
    tokens: IndexMap<String, String>,
}

impl Server {
    async fn send(&self, role: &str, ask: &Ask) -> Result<Answer> {
        let mut request = Fetch::new(format!("{}{}", self.base, ask.path))
            .method(&ask.method)
            .timeout(60_000.0);
        if let Some(token) = self.tokens.get(role) {
            request = match ask.kind {
                Kind::Page => request.set("cookie", format!("{}={token}", self.cookie)),
                _ => request.set("authorization", format!("JWT {token}")),
            };
        }
        if let Some(body) = &ask.body {
            request = request
                .body(body.to_string())
                .set("content-type", "application/json");
        }
        let fetched = fetch(request)
            .await
            .map_err(|error| Error::internal(format!("{}: {}", self.base, error.message)))?;
        let content_type = fetched.headers.get("content-type");
        let content_type = content_type.and_then(|value| value.to_str().ok());
        let content_type = content_type.unwrap_or_default().to_ascii_lowercase();
        let bytes = fetched.bytes();
        let text = || String::from_utf8_lossy(&bytes).replace(&self.base, "");
        let redirect = match ask.kind {
            Kind::Page => next_redirect(&text()),
            _ => None,
        };
        let path = redirect.unwrap_or_else(|| fetched.url.replacen(&self.base, "", 1));
        let is_json = ask.kind == Kind::Api && content_type.starts_with("application/json");
        Ok(Answer {
            status: fetched.status,
            path: path.split('?').next().unwrap_or_default().to_owned(),
            body: match is_json {
                true => serde_json::from_str(&text()).ok(),
                false => None,
            },
            bytes: match ask.kind {
                Kind::Page => Vec::new(),
                _ => bytes.to_vec(),
            },
            content_type,
        })
    }

    async fn login(
        &mut self,
        api: &str,
        role: &str,
        collection: &str,
        login: &Login,
    ) -> Result<()> {
        let body = Value::Object(login.credentials.clone());
        let ask = Ask::new("POST", format!("{api}/{collection}/login")).body(body);
        let answer = self.send(VISITOR, &ask).await?;
        let token = answer.body.as_ref().and_then(|body| body["token"].as_str());
        let Some(token) = token else {
            return Err(Error::internal(format!(
                "{} answered {} to the login of {role}.",
                self.base, answer.status
            )));
        };
        self.tokens.insert(role.into(), token.into());
        Ok(())
    }
}

fn next_redirect(page: &str) -> Option<String> {
    let (_, rest) = page.split_once("NEXT_REDIRECT;")?;
    rest.split(';').nth(1).map(str::to_owned)
}

struct Run {
    config: Arc<SanitizedConfig>,
    original: Server,
    ported: Server,
    plan: Plan,
}

struct Outcome {
    original: Answer,
    ported: Answer,
    times: [Duration; 2],
}

impl Run {
    async fn ask_both(&self, role: &str, asks: [&Ask; 2]) -> Result<Outcome> {
        let timed = async |server: &Server, ask: &Ask| {
            let start = Instant::now();
            let answer = server.send(role, ask).await?;
            Ok::<_, Error>((answer, start.elapsed()))
        };
        let (original, ported) =
            tokio::try_join!(timed(&self.original, asks[0]), timed(&self.ported, asks[1]))?;
        Ok(Outcome {
            times: [original.1, ported.1],
            original: original.0,
            ported: ported.0,
        })
    }
}

#[derive(Default)]
struct Totals {
    report: Report,
    times: [Duration; 2],
}

impl Totals {
    fn add(&mut self, run: &Run, role: &str, ask: &Ask, found: Vec<Difference>, outcome: &Outcome) {
        self.times[0] += outcome.times[0];
        self.times[1] += outcome.times[1];
        let only_original_fails = outcome.original.is_failure() && !outcome.ported.is_failure();
        let request = format!("as {role}: {}", ask.describe());
        self.report.add(
            &ask.group(),
            &request,
            only_original_fails,
            found,
            &run.plan.ignore,
        );
    }
}

async fn ask_all(
    run: &Arc<Run>,
    role: &str,
    asks: Vec<Ask>,
    totals: &mut Totals,
) -> Result<Vec<Option<Value>>> {
    let limit = Arc::new(Semaphore::new(AT_ONCE));
    let mut open = JoinSet::new();
    for (index, ask) in asks.into_iter().enumerate() {
        let (run, role, limit) = (run.clone(), role.to_owned(), limit.clone());
        open.spawn(async move {
            let _permit = limit.acquire().await;
            let outcome = run.ask_both(&role, [&ask, &ask]).await;
            (index, ask, outcome)
        });
    }
    let mut done = open.join_all().await;
    done.sort_by_key(|(index, ..)| *index);
    let mut bodies = Vec::new();
    for (_, ask, outcome) in done {
        let outcome = outcome?;
        let found = compare(Phase::Read, &outcome.original, &outcome.ported);
        totals.add(run, role, &ask, found, &outcome);
        bodies.push(outcome.original.body);
    }
    Ok(bodies)
}

fn docs(body: Option<&Value>) -> Vec<Document> {
    let docs = body.and_then(|body| body.get("docs")?.as_array());
    let docs = docs.into_iter().flatten();
    docs.filter_map(Value::as_object).cloned().collect()
}

async fn read(run: &Arc<Run>, role: &str, schema: &str, totals: &mut Totals) -> Result<Documents> {
    let api = run.config.routes.api.clone();
    let asks = reads::start(&run.config);
    let paths: Vec<_> = asks.iter().map(|ask| ask.path.clone()).collect();
    let bodies = ask_all(run, role, asks, totals).await?;
    let body = |path: String| {
        let index = paths.iter().position(|own| *own == path)?;
        bodies[index].as_ref()
    };

    let mut documents = Documents::new();
    let mut more = Vec::new();
    let collections = run.config.collections.iter();
    for collection in collections.filter(|collection| !reads::is_internal(&collection.slug)) {
        let base = format!("{api}/{}", collection.slug);
        let own = docs(body(format!("{base}?limit=20&depth=0")));
        let versions = docs(body(format!("{base}/versions?limit=5&depth=0")));
        more.extend(reads::about_documents(&base, &own, &versions));
        documents.insert(collection.slug.clone(), own);
    }
    let mut files = Vec::new();
    for body in bodies.iter().flatten() {
        reads::files(body, &api, &mut files);
    }
    more.extend(files.into_iter().map(Ask::file));

    if !run.config.graphql.disable {
        let path = format!("{api}{}", run.config.routes.graphql);
        let queries = Schema::parse(schema).queries(GRAPHQL_DEPTH);
        more.extend(
            queries
                .into_iter()
                .map(|query| Ask::new("POST", path.clone()).body(json!({ "query": query }))),
        );
    }
    let first = documents.iter().filter_map(|(slug, docs)| {
        let id = docs.first()?.id()?;
        Some((slug.clone(), id.to_string()))
    });
    more.extend(reads::pages(&run.config, &first.collect()));
    let own = run.plan.requests.iter().filter(|ask| ask.method == "GET");
    more.extend(own.cloned());
    ask_all(run, role, more, totals).await?;
    Ok(documents)
}

type Documents = IndexMap<String, Vec<Document>>;

fn print(args: &CommandArgs, totals: &Totals) {
    for ((group, _), kind) in &totals.report.kinds {
        let difference = &kind.difference;
        args.print(format!(
            "{group}: {}\n  original: {}\n  ported:   {}\n  {} times, first {}\n",
            difference.place, difference.original, difference.ported, kind.count, kind.request
        ));
    }
    for (group, count) in &totals.report.failures {
        args.print(format!("{group}: only the original fails, {count} times"));
    }
    let [original, ported] = totals.times.map(|time| time.as_secs_f64());
    args.print(format!(
        "{} requests, {} kinds of differences, {} differences ignored. To {} requests the original answered with an error of its own and the port without one. The original took {original:.1} s, the port {ported:.1} s.",
        totals.report.requests,
        totals.report.kinds.len(),
        totals.report.ignored,
        totals.report.failures.values().sum::<usize>(),
    ));
}

fn result(totals: &Totals) -> Value {
    let kinds = totals.report.kinds.iter().map(|((group, _), kind)| {
        json!({
            "requests": group,
            "place": kind.difference.place,
            "original": kind.difference.original,
            "ported": kind.difference.ported,
            "count": kind.count,
            "first": kind.request,
        })
    });
    let [original, ported] = totals.times.map(|time| time.as_secs_f64());
    json!({
        "differences": kinds.collect::<Vec<_>>(),
        "onlyOriginalFails": totals.report.failures,
        "ignored": totals.report.ignored,
        "requests": totals.report.requests,
        "seconds": { "original": original, "ported": ported },
    })
}

async fn run(args: CommandArgs, id_type: IdType, allows_ids: bool) -> Result<CommandOutput> {
    let config = args.config();
    let text = |name: &str| args.args.text(name).map(str::to_owned);
    let server = |name: &str| {
        let base = text(name).ok_or_else(|| Error::internal(format!("--{name} is missing.")))?;
        Ok::<_, Error>(Server {
            base: base.trim_end_matches('/').into(),
            cookie: format!("{}-token", config.cookie_prefix),
            tokens: IndexMap::new(),
        })
    };
    let plan = match text("plan") {
        Some(path) => serde_json::from_str(&fs::read_to_string(&path)?)?,
        None => Plan::default(),
    };
    let mut run = Run {
        original: server("original")?,
        ported: server("ported")?,
        config: config.clone(),
        plan,
    };
    let api = config.routes.api.clone();
    for (role, login) in run.plan.users.clone() {
        let collection = login.collection.as_ref().or(config.admin.user.as_ref());
        let collection = collection
            .ok_or_else(|| Error::internal(format!("The plan gives {role} no collection.")))?;
        for server in [&mut run.original, &mut run.ported] {
            server.login(&api, &role, collection, &login).await?;
        }
    }
    let schema = print_schema(&config, id_type, allows_ids)?;
    let run = Arc::new(run);
    let mut totals = Totals::default();
    let roles: Vec<_> = run.plan.users.keys().cloned().collect();
    let roles: Vec<_> = [VISITOR.to_owned()].into_iter().chain(roles).collect();
    let mut documents = Documents::new();
    for role in &roles {
        args.print(format!("Reading as {role}"));
        documents = read(&run, role, &schema, &mut totals).await?;
    }
    if args.args.get("writes") == Some(&Value::Bool(true)) {
        for role in &roles {
            args.print(format!("Writing as {role}"));
            writes::write(&run, role, &documents, &mut totals).await?;
        }
    }
    if !args.is_json {
        print(&args, &totals);
    }
    Ok(CommandOutput {
        exit_code: u8::from(!totals.report.kinds.is_empty()),
        result: Some(result(&totals)),
    })
}

pub fn command(id_type: IdType, allows_ids: bool) -> Command {
    let text = |description: &str| json!({ "type": "string", "description": description });
    Command::new("Send the same requests to the original app and to this one, and show what differs.")
        .help_group("Core commands")
        .required("original", text("The address of the original app, such as http://localhost:3000."))
        .required("ported", text("The address of the ported app, on a copy of the same database."))
        .optional("plan", text("A JSON file with the users to log in, own requests and what to ignore."))
        .optional(
            "writes",
            json!({
                "type": "boolean",
                "default": false,
                "description": "Also create, change and delete documents. Changes both databases.",
            }),
        )
        .examples([
            "cargohold compare --original http://localhost:3000 --ported http://localhost:3001 --plan compare.json --writes",
        ])
        .handler(move |args: CommandArgs| run(args, id_type, allows_ids))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_requests_that_only_differ_in_values() {
        let group = |ask: Ask| ask.group();
        assert_eq!(
            group(Ask::get("/api/posts/12?depth=1".into())),
            "GET /api/posts/:id"
        );
        assert_eq!(
            group(Ask::get(
                "/api/posts?depth=0&where[a%2Eb][equals]=1&sort=c%2Ed,id".into()
            )),
            "GET /api/posts?where[a.b][equals]&sort=c.d"
        );
        let query = json!({ "query": "{ Posts(limit: 5) { docs { id } } }" });
        assert_eq!(
            group(Ask::new("POST", "/api/graphql".into()).body(query)),
            "GraphQL Posts"
        );
    }

    #[test]
    fn reads_the_address_of_a_redirect_in_a_page() {
        let page = r#"c:E{"digest":"NEXT_REDIRECT;replace;/admin/login?redirect=%2Fadmin;307;"}"#;
        assert_eq!(
            next_redirect(page).as_deref(),
            Some("/admin/login?redirect=%2Fadmin")
        );
        assert_eq!(next_redirect("<h1>Dashboard</h1>"), None);
    }
}
