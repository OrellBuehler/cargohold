# Monitoring

Sends logs, traces, metrics and errors to other systems. [How to use it](../monitoring.md) has its own page.

| | |
| --- | --- |
| Stage | 4 |
| Owns | `crates/monitoring` |
| Starts after | [Web and REST](web-and-rest.md), [Jobs and services](jobs-and-services.md) |
| Contracts | [5. Operations](../contracts.md#5-operations), [1. App definition](../contracts.md#1-app-definition) |
| Needed by | Nothing |

Payload has no such part, apart from its plugin for Sentry.

## State

- **There:** everything on [that page](../monitoring.md), for all three databases.
- **Missing:** gRPC, JSON, own certificates, an address for Prometheus to read from, and a `traceparent` header on requests to other services.

### How it is built

- **Other crates only use `tracing`.** They open spans with the names in `cargohold_contracts::spans`, and the layers in `crates/monitoring` turn spans and events into what each system wants. Without a layer that listens, a span costs one comparison.
- **Fields have OpenTelemetry's names,** such as `http.route`, so that nothing translates them. `otel.name` is the name of a span once the route or statement is known.
- **Operations** are wrapped once, by `Operations::traced`. A new operation in `traced!` gets its span from there.
- **Statements** get theirs in the pool of each database, with `statement_span`. `crates/sql` finds the table in the text.
- **OpenTelemetry** is the official library. Its exports go through the HTTP client of `crates/files`, which has HTTPS without C.
- **Sentry's client** is our own, because the official one brings C or a second HTTP client, and its layer for `tracing` loses the log lines of a request each time the request waits. It only needs `SENTRY_DSN` and writes the same envelopes. It adds no dependency.
- **Images** come in four variants, chosen by `FEATURES` in the `Dockerfile` of an app. `images.yml` here builds the website example in all four, and a new app, when the parts they are made of change and every Monday. `image.sh` starts each image and reads its log. New apps have an `images.yml` of their own, which publishes.
- **What the terminal shows already,** such as a panic, is logged with the target `PRINTED`, which the terminal leaves out.

## Done when

- `crates/cargohold/tests/monitoring.rs` passes. It starts an app, plays the receiver and reads what arrives.
- An app reports to a real collector and a real GlitchTip.

## Watch out

- Data about sending data must not be sent: exporters use `Client::send_once`, which opens no span, and events of `opentelemetry` go to the terminal only.
- `tracing-opentelemetry` starts a span when it is entered and ignores a later `otel.name`. `Names` sets it.
- The official OpenTelemetry exporters run on threads without Tokio, so their requests are handed to the app's runtime.
