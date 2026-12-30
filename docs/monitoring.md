# Monitoring

An app sends its logs, traces and metrics to any receiver that speaks [OpenTelemetry](https://opentelemetry.io), and its errors to [Sentry](https://sentry.io) or [GlitchTip](https://glitchtip.com). Environment variables turn this on, so one build works for every deployment. No code is needed.

## Build it in

Both parts are features of the app. A program without them does not contain their libraries.

```toml
[features]
otel = ["cargohold/otel"]
sentry = ["cargohold/sentry"]
```

```sh
cargohold build --features otel,sentry
```

When a variable asks for a part that was not built in, the app says so in its log.

### Images

The `Dockerfile` of an app takes the same names:

```sh
docker build --build-arg FEATURES=otel,sentry -t my-app .
```

New apps come with the workflow `.github/workflows/images.yml`. It builds the four variants side by side, and publishes them to the packages of the app's repository when a version is tagged. For the tag `v1.2.0`:

| Image | Contains |
| --- | --- |
| `ghcr.io/you/my-app:1.2.0` | The app |
| `ghcr.io/you/my-app:1.2.0-otel` | and OpenTelemetry |
| `ghcr.io/you/my-app:1.2.0-sentry` | and Sentry |
| `ghcr.io/you/my-app:1.2.0-otel-sentry` | and both |

Remove the lines of the matrix that nobody deploys. Both parts together make the program 2 MB larger.

There is no ready-made image of Cargohold, because the config of an app is compiled into its program.

## OpenTelemetry

```sh
OTEL_EXPORTER_OTLP_ENDPOINT=http://collector:4318
```

This sends all three kinds of data. The variables are the [standard ones](https://opentelemetry.io/docs/specs/otel/configuration/sdk-environment-variables/):

| Variable | |
| --- | --- |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | The receiver. `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT`, `…_METRICS_ENDPOINT` and `…_LOGS_ENDPOINT` name one for a single kind, with the whole path. |
| `OTEL_TRACES_EXPORTER`, `OTEL_METRICS_EXPORTER`, `OTEL_LOGS_EXPORTER` | `none` turns a kind off, `otlp` turns it on. |
| `OTEL_EXPORTER_OTLP_HEADERS` | Headers for the receiver, such as `authorization=Bearer%20abc` |
| `OTEL_EXPORTER_OTLP_COMPRESSION` | `gzip` |
| `OTEL_EXPORTER_OTLP_TIMEOUT` | Milliseconds, 10000 unless set |
| `OTEL_SERVICE_NAME` | The name of the program unless set |
| `OTEL_RESOURCE_ATTRIBUTES` | More about the deployment, such as `deployment.environment.name=staging,service.version=1.2.0` |
| `OTEL_TRACES_SAMPLER`, `OTEL_TRACES_SAMPLER_ARG` | Fewer traces: `parentbased_traceidratio` and `0.1` send one in ten |
| `OTEL_METRIC_EXPORT_INTERVAL` | Milliseconds, 60000 unless set |
| `OTEL_SDK_DISABLED` | `true` turns everything off |

The data goes out as protobuf over HTTP. Collectors take that on port 4318. gRPC, JSON, own certificates and an address that Prometheus reads from are not there. Prometheus takes OpenTelemetry's metrics itself with `--web.enable-otlp-receiver`: set `OTEL_METRICS_EXPORTER=otlp` and `OTEL_EXPORTER_OTLP_METRICS_ENDPOINT=http://prometheus:9090/api/v1/otlp/v1/metrics`.

### Traces

Each request is a trace: the request, the operations in it such as `find posts`, also those that hooks start, the statements in the database, and requests to other services. A background job is one too. A request with a `traceparent` header continues the trace of the website that sent it.

### Metrics

| Metric | By |
| --- | --- |
| `http.server.request.duration` | route, method, status |
| `http.server.active_requests` | method |
| `http.client.request.duration` | host, method, status |
| `cargohold.operation.duration` | operation, collection or global, error |
| `cargohold.job.duration` | task or workflow, queue, outcome |
| `db.client.operation.duration` | statement, table, error |
| `db.client.connection.count`, `db.client.connection.max` | idle or used |
| `process.cpu.time`, `process.memory.usage`, `process.uptime` | |

The durations are histograms, so they also count. `http.server.request.duration` with the status 500 is the number of failed requests.

Metrics of several copies of an app are told apart by `service.instance.id`, which is the name of the host. Give it in `OTEL_RESOURCE_ATTRIBUTES` when two run on one host.

### Logs

The same lines as on the terminal, with the trace they belong to. `LOG_LEVEL` applies to both. `DISABLE_LOGGING=true` only silences the terminal.

## Sentry and GlitchTip

```sh
SENTRY_DSN=https://key@glitchtip.example.com/1
```

| Variable | |
| --- | --- |
| `SENTRY_DSN` | The address of the project |
| `SENTRY_ENVIRONMENT` | `production` unless set |
| `SENTRY_RELEASE` | The version of the app |
| `SENTRY_NAME` | The name of the server |
| `SENTRY_SAMPLE_RATE` | The share of errors that are sent, 1 unless set |
| `SENTRY_TRACES_SAMPLE_RATE` | The share of requests and jobs whose duration is sent, 0 unless set |

These are sent:

- Answers with a status of 500 and above, with the method and address of the request
- Panics, with their stack
- Everything that is logged as an error, such as an email that could not be sent
- What ended the server, or kept it from starting
- What the app reports itself with `cargohold::js::capture_exception` and `capture_message`, the counterparts of `Sentry.captureException` and `captureMessage`, with their tags and extra data. What it notes before with `add_breadcrumb`, as with `Sentry.addBreadcrumb`, comes with the next error of the same request

Each comes with the log lines of its request. Errors that differ only in numbers and IDs are one issue.

An app with [Payload's Sentry plugin](areas/official-plugins.md) keeps it. The plugin adds the logged-in user to failed requests, and has options for what to send. With both, a failed request is reported once, by the plugin, and the rest by the `sentry` feature.

## What stays out

Request bodies, headers, cookies, query strings, the logged-in user and the values in statements are not sent. Log lines and messages of errors are sent as they are, so they hold what the app writes into them.

When a receiver cannot be reached, the app says so once and goes on. Data that waits for longer than its queue is long is dropped.

## Own data

`cargohold` uses the macros of [`tracing`](https://docs.rs/tracing), and so can the app:

```rust
tracing::info!(order = 42, "order was paid");
let span = tracing::info_span!("send invoice");
```

A program that calls `cargohold::start` instead of `cargohold::run` turns monitoring on and off itself:

```rust
let monitoring = cargohold::Monitoring::start();
let cms = cargohold::start(config).await?;
monitoring.watch(&cms.db);
// …
monitoring.stop().await;
```
