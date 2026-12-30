#![cfg(all(feature = "otel", feature = "sentry"))]

use std::{
    collections::BTreeMap,
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};

use cargohold::{
    AccessArgs, Collection, Config, Document, Endpoint, Error, Jobs, LocalApi, Program, QueueJob,
    Req, Response, Result, RunJobs, Task, TaskArgs, Value,
    js::{add_breadcrumb, capture_exception, capture_message},
    json,
    plugins::sentry::{SentryOptions, sentry_plugin},
    run_command, sqlite, text,
};
use opentelemetry_proto::tonic::{
    collector::{
        logs::v1::ExportLogsServiceRequest, metrics::v1::ExportMetricsServiceRequest,
        trace::v1::ExportTraceServiceRequest,
    },
    common::v1::{KeyValue, any_value},
    metrics::v1::metric::Data,
    trace::v1::Span,
};
use prost::Message;

const TRACE: &str = "0af7651916cd43dd8448eb211c80319c";

async fn work(req: Req) -> Result<Response> {
    let job = QueueJob::new().task("fail").override_access(true);
    req.cms.queue(job).await?;
    let run = RunJobs::new().override_access(true).silent(true);
    req.cms.run(run).await?;
    Ok(Response::default())
}

fn config() -> Config {
    let fail = Task::new("fail")
        .handler(|_: TaskArgs| async { Err::<Document, _>(Error::internal("the job is broken")) });
    let config = Config::new("secret", sqlite(env::var("TEST_DATABASE").unwrap()))
        .collection(
            Collection::new("posts")
                .read_access(|_: AccessArgs| true)
                .field(text("title")),
        )
        .jobs(Jobs::new().tasks([fail]))
        .endpoint(Endpoint::get("/broken", |_| async {
            tracing::info!(step = 1, "about to break");
            Err::<Response, _>(Error::internal("item 42 is missing"))
        }))
        .endpoint(Endpoint::get("/panic", |_| async {
            if env::var_os("TEST_DATABASE").is_some() {
                panic!("this was not expected");
            }
            Ok::<_, Error>(Response::default())
        }))
        .endpoint(Endpoint::get("/log", |_| async {
            tracing::error!(shelf = "a", "shelf 7 is empty");
            Ok::<_, Error>(Response::default())
        }))
        .endpoint(Endpoint::get("/captured", |_| async {
            add_breadcrumb(json!({
                "category": "checkout",
                "level": "debug",
                "message": "the card is read",
                "data": { "last4": "4242" },
            }));
            let error = Error::internal("the card was refused").with_name("CardError");
            let context = json!({ "contexts": { "shop": { "id": 3 } }, "tags": { "step": "pay" } });
            capture_exception(&error, context);
            capture_message("the stock is low", "warning");
            Ok::<_, Error>(Response::default())
        }))
        .endpoint(Endpoint::get("/work", work));
    if env::var_os("TEST_PLUGIN").is_none() {
        return config;
    }
    config.plugin(sentry_plugin(
        SentryOptions::new().dsn(env::var("SENTRY_DSN").unwrap()),
    ))
}

#[test]
#[ignore = "the app that the other tests start"]
fn app() {
    let program = Program {
        name: "app".into(),
        description: "An app.".into(),
        commands: Default::default(),
    };
    let arguments = [
        "start",
        "--port",
        "0",
        "--hostname",
        "127.0.0.1",
        "--development",
    ];
    let _ = run_command(program, config(), &arguments.map(String::from));
}

struct Received {
    path: String,
    body: Vec<u8>,
}

#[derive(Clone, Default)]
struct Receiver(Arc<Mutex<Vec<Received>>>);

impl Receiver {
    fn start() -> (Self, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let receiver = Self::default();
        let received = receiver.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let received = received.clone();
                thread::spawn(move || received.answer(&stream.unwrap()));
            }
        });
        (receiver, address)
    }

    fn answer(&self, stream: &TcpStream) {
        let mut reader = BufReader::new(stream);
        let mut lines = Vec::<String>::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or_default() == 0 {
                return;
            }
            let line = line.trim_end().to_lowercase();
            if !line.is_empty() {
                lines.push(line);
                continue;
            }
            let length = lines
                .iter()
                .find_map(|line| line.strip_prefix("content-length: "));
            let mut body = vec![0; length.unwrap().parse().unwrap()];
            reader.read_exact(&mut body).unwrap();
            let path = lines[0].split(' ').nth(1).unwrap().to_owned();
            self.0.lock().unwrap().push(Received { path, body });
            lines.clear();
            let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n";
            (&*stream).write_all(answer).unwrap();
        }
    }

    fn all<T>(&self, path: &str, read: impl Fn(&[u8]) -> T) -> Vec<T> {
        let received = self.0.lock().unwrap();
        let received = received.iter().filter(|received| received.path == path);
        received.map(|received| read(&received.body)).collect()
    }

    fn spans(&self) -> Vec<Span> {
        self.all("/v1/traces", |body| {
            ExportTraceServiceRequest::decode(body).unwrap()
        })
        .into_iter()
        .flat_map(|request| request.resource_spans)
        .flat_map(|resource| resource.scope_spans)
        .flat_map(|scope| scope.spans)
        .collect()
    }

    fn reports(&self, kind: &str) -> Vec<Value> {
        let items = self.all("/api/7/envelope/", |body| {
            let lines: Vec<&[u8]> = body.split(|byte| *byte == b'\n').collect();
            let [_, header, item, _] = lines[..] else {
                panic!("an envelope has three lines");
            };
            let header: Value = serde_json::from_slice(header).unwrap();
            (header["type"] == kind).then(|| serde_json::from_slice(item).unwrap())
        });
        items.into_iter().flatten().collect()
    }
}

struct App {
    address: String,
    child: Child,
    log: Option<thread::JoinHandle<String>>,
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

impl App {
    fn start(name: &str, variables: &[(&str, &str)]) -> Self {
        let folder = env::temp_dir().join(format!("cargohold-monitoring-{name}"));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", "app", "--ignored", "--nocapture"])
            .env("TEST_DATABASE", format!("file:{}/db", folder.display()))
            .envs(variables.iter().copied())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut errors = BufReader::new(child.stderr.take().unwrap());
        let mut log = String::new();
        let address = loop {
            let mut line = String::new();
            assert_ne!(errors.read_line(&mut line).unwrap(), 0, "{log}");
            if let Some(address) = line.strip_prefix("Listening on http://") {
                break address.trim_end().to_owned();
            }
            log.push_str(&line);
        };
        let log = thread::spawn(move || {
            errors.read_to_string(&mut log).unwrap();
            log
        });
        Self {
            address,
            child,
            log: Some(log),
        }
    }

    fn get(&self, path: &str) -> u16 {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nhost: shop.example\r\nconnection: close\r\n\
             traceparent: 00-{TRACE}-b7ad6b7169203331-01\r\n\r\n"
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer[9..12].parse().unwrap()
    }

    fn stop(mut self) -> String {
        let id = self.child.id().to_string();
        assert!(Command::new("kill").arg(id).status().unwrap().success());
        assert!(self.child.wait().unwrap().success());
        self.log.take().unwrap().join().unwrap()
    }
}

fn values(attributes: &[KeyValue]) -> BTreeMap<String, String> {
    let text = |attribute: &KeyValue| match attribute.value.clone()?.value? {
        any_value::Value::StringValue(text) => Some(text),
        any_value::Value::IntValue(number) => Some(number.to_string()),
        _ => None,
    };
    let values = attributes.iter();
    values
        .filter_map(|attribute| Some((attribute.key.clone(), text(attribute)?)))
        .collect()
}

#[test]
fn requests_become_traces_metrics_and_logs() {
    let (receiver, address) = Receiver::start();
    let endpoint = format!("http://{address}");
    let app = App::start(
        "otel",
        &[
            ("OTEL_EXPORTER_OTLP_ENDPOINT", &endpoint),
            ("OTEL_SERVICE_NAME", "shop"),
        ],
    );
    assert_eq!(app.get("/api/posts"), 200);
    assert_eq!(app.get("/api/broken"), 500);
    assert_eq!(app.get("/api/panic"), 500);
    assert_eq!(app.get("/api/work"), 200);
    let log = app.stop();
    assert!(log.contains("ERROR APIError: item 42 is missing"), "{log}");
    assert!(!log.contains("ERROR panicked"), "{log}");

    let spans = receiver.spans();
    let find = |name: &str| spans.iter().find(|span| span.name == name).unwrap();
    let request = find("GET /api/posts");
    let operation = find("find posts");
    let statement = spans
        .iter()
        .find(|span| span.name == "SELECT posts" && span.parent_span_id == operation.span_id);
    assert_eq!(operation.parent_span_id, request.span_id);
    assert_eq!(
        statement.map(|span| &span.trace_id),
        Some(&request.trace_id)
    );
    let trace: String = request
        .trace_id
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(trace, TRACE);
    let attributes = values(&request.attributes);
    assert_eq!(attributes["http.route"], "/api/posts");
    assert_eq!(attributes["http.response.status_code"], "200");
    let broken = find("GET /api/broken").status.clone().unwrap();
    assert_eq!(
        (broken.code, &*broken.message),
        (2, "APIError: item 42 is missing")
    );
    let job = values(&find("job fail").attributes);
    assert_ne!(job["cargohold.job.outcome"], "success");

    let metrics: Vec<_> = receiver
        .all("/v1/metrics", |body| {
            ExportMetricsServiceRequest::decode(body).unwrap()
        })
        .into_iter()
        .flat_map(|request| request.resource_metrics)
        .collect();
    let resource = values(&metrics[0].resource.as_ref().unwrap().attributes);
    assert_eq!(resource["service.name"], "shop");
    let metrics = metrics.last().unwrap().scope_metrics.iter();
    let metrics: Vec<_> = metrics.flat_map(|scope| &scope.metrics).collect();
    for name in [
        "cargohold.job.duration",
        "cargohold.operation.duration",
        "db.client.connection.max",
        "db.client.operation.duration",
        "http.server.active_requests",
        "process.uptime",
    ] {
        assert!(metrics.iter().any(|metric| metric.name == name), "{name}");
    }
    let requests = metrics
        .iter()
        .find(|metric| metric.name == "http.server.request.duration");
    let Some(Data::Histogram(requests)) = &requests.unwrap().data else {
        panic!("the duration of requests is a histogram");
    };
    let count = |route: &str, status: Option<&str>| {
        let points = requests.data_points.iter();
        let mut points = points.filter(|point| {
            let values = values(&point.attributes);
            values.get("http.route").map(String::as_str) == Some(route)
                && values.get("http.response.status_code").map(String::as_str) == status
        });
        points.next().map(|point| point.count)
    };
    assert_eq!(count("/api/posts", Some("200")), Some(1));
    assert_eq!(count("/api/broken", Some("500")), Some(1));
    assert_eq!(count("/api/panic", Some("500")), Some(1));

    let logs: Vec<_> = receiver
        .all("/v1/logs", |body| {
            ExportLogsServiceRequest::decode(body).unwrap()
        })
        .into_iter()
        .flat_map(|request| request.resource_logs)
        .flat_map(|resource| resource.scope_logs)
        .flat_map(|scope| scope.log_records)
        .collect();
    let logged = logs.iter().find(|record| {
        let body = record.body.clone().and_then(|body| body.value);
        body == Some(any_value::Value::StringValue(
            "APIError: item 42 is missing".into(),
        ))
    });
    assert_eq!(logged.unwrap().severity_text, "ERROR");
    assert!(!logged.unwrap().trace_id.is_empty());
    let panics = logs.iter().map(|record| values(&record.attributes));
    let panics =
        panics.filter(|values| values.get("exception.type").is_some_and(|it| it == "panic"));
    assert_eq!(panics.count(), 1);
}

#[test]
fn errors_are_reported_to_sentry_once() {
    for plugin in [&[][..], &[("TEST_PLUGIN", "1")]] {
        let (receiver, address) = Receiver::start();
        let dsn = format!("http://key@{address}/7");
        let mut variables = vec![
            ("SENTRY_DSN", &*dsn),
            ("SENTRY_ENVIRONMENT", "staging"),
            ("SENTRY_TRACES_SAMPLE_RATE", "1"),
        ];
        variables.extend(plugin);
        let app = App::start(&format!("sentry-{}", plugin.len()), &variables);
        assert_eq!(app.get("/api/posts?where[nope][equals]=1"), 400);
        assert_eq!(app.get("/api/broken?token=1"), 500);
        assert_eq!(app.get("/api/panic"), 500);
        assert_eq!(app.get("/api/log"), 200);
        assert_eq!(app.get("/api/captured"), 200);
        app.stop();

        let events = receiver.reports("event");
        let titles: Vec<_> = events
            .iter()
            .map(|event| match &event["exception"]["values"][0]["value"] {
                Value::Null => event["message"].as_str().unwrap(),
                value => value.as_str().unwrap(),
            })
            .collect();
        let mut sorted = titles.clone();
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            [
                "item 42 is missing",
                "shelf 7 is empty",
                "the card was refused",
                "the stock is low",
                "this was not expected"
            ]
        );
        let event = |title: &str| {
            let index = titles.iter().position(|found| *found == title);
            &events[index.unwrap()]
        };
        assert!(events.iter().all(|event| event["environment"] == "staging"));
        let panic = &event("this was not expected");
        assert_eq!(panic["transaction"], "GET /api/panic");
        let frames = panic["exception"]["values"][0]["stacktrace"]["frames"].as_array();
        assert!(frames.unwrap().iter().any(|frame| {
            let function = frame["function"].as_str().unwrap_or_default();
            function.contains("monitoring::config") && frame["in_app"] == true
        }));
        let log = event("shelf 7 is empty");
        assert_eq!(log["fingerprint"][1], "shelf # is empty");
        assert_eq!(log["extra"], json!({ "shelf": "a" }));
        let card = event("the card was refused");
        assert_eq!(card["exception"]["values"][0]["type"], "CardError");
        assert_eq!(card["tags"], json!({ "step": "pay" }));
        let own = card["breadcrumbs"]["values"].as_array().unwrap();
        let own = own
            .iter()
            .find(|own| own["category"] == "checkout")
            .unwrap();
        assert_eq!(own["message"], "the card is read");
        assert_eq!(own["level"], "debug");
        assert_eq!(own["data"], json!({ "last4": "4242" }));
        assert_eq!(card["contexts"]["shop"]["id"], 3);
        assert_eq!(card["contexts"]["trace"]["op"], "http.server");
        assert_eq!(event("the stock is low")["level"], "warning");
        if plugin.is_empty() {
            let broken = event("item 42 is missing");
            let expected = json!({
                "method": "GET",
                "url": "http://shop.example/api/broken",
            });
            assert_eq!(broken["request"], expected);
            assert_eq!(broken["contexts"]["response"]["status_code"], 500);
            let breadcrumb = &broken["breadcrumbs"]["values"][0];
            assert_eq!(breadcrumb["message"], "about to break");
            assert_eq!(
                broken["fingerprint"],
                json!(["APIError", "item # is missing"])
            );
        }
        let transactions = receiver.reports("transaction");
        let posts = transactions
            .iter()
            .find(|transaction| transaction["transaction"] == "GET /api/broken");
        let trace = &posts.unwrap()["contexts"]["trace"];
        assert_eq!(trace["status"], "internal_error");
        assert_eq!(trace["op"], "http.server");
    }
}

#[test]
fn a_missing_receiver_is_told_once_and_stops_nothing() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let endpoint = format!("http://{address}");
    let dsn = format!("http://key@{address}/7");
    let app = App::start(
        "missing",
        &[
            ("OTEL_BSP_SCHEDULE_DELAY", "50"),
            ("OTEL_METRIC_EXPORT_INTERVAL", "50"),
            ("OTEL_EXPORTER_OTLP_ENDPOINT", &endpoint),
            ("OTEL_EXPORTER_OTLP_PROTOCOL", "grpc"),
            ("OTEL_LOGS_EXPORTER", "none"),
            ("SENTRY_DSN", &dsn),
        ],
    );
    for _ in 0..3 {
        assert_eq!(app.get("/api/broken"), 500);
        thread::sleep(std::time::Duration::from_millis(100));
    }
    let log = app.stop();
    for text in [
        "OTEL_EXPORTER_OTLP_PROTOCOL=grpc is not supported",
        "OpenTelemetry traces cannot be sent",
        "reports for Sentry cannot be sent",
    ] {
        assert_eq!(log.matches(text).count(), 1, "{log}");
    }
    assert!(!log.contains("Export"), "{log}");
}
