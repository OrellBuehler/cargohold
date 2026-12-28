<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/cargohold-dark.svg">
    <img src="assets/logo/cargohold.svg" alt="Cargohold" width="360">
  </picture>
</h1>

A headless CMS in Rust, aiming for compatibility with apps built on [Payload](https://github.com/payloadcms/payload).

Status: before the first release. Collections, globals, versions, uploads, login, access rules, hooks, jobs, REST, GraphQL and the admin panel work on Postgres, SQLite and MongoDB, in the same tables and collections as Payload. The [area pages](docs/areas/README.md) list what is missing or different.

- **Same answers.** Payload's [website](examples/website) and [ecommerce](examples/ecommerce) templates run on Cargohold and answer 7,698 requests like the originals.
- **Same admin panel.** Payload's React panel runs in the browser, on data from Rust.
- **Your functions in Rust.** [A tool](docs/porting.md) converts the config, hooks and access rules of an app. What it cannot convert is listed.
- **No C, no `unsafe`.** Nothing in a program is compiled from C or C++, and Cargohold's own code has no `unsafe`. [Each dependency that has some](.github/unsafe-dependencies.txt) is listed with a reason.
- **One small program.** It starts in 28 ms instead of 827 ms, needs 28 MB of memory instead of 189 MB, and answers 2 to 8 times as many requests as Payload on the same machine. [Builds are slower](bench/README.md#where-cargohold-is-not-better).

## Start

```sh
cargo install --git https://github.com/OrellBuehler/cargohold cargohold-cli
cargohold new my-app
```

This needs Rust, and [Bun](https://bun.sh) to build the admin panel.

## Read on

- [Port an app](docs/porting.md): the steps from a Payload app to Cargohold
- [Monitoring](docs/monitoring.md): logs, traces, metrics and errors for OpenTelemetry, Sentry and GlitchTip
- [Speed](bench/README.md): measured against Payload, with the way to repeat it
- [Compatibility](docs/compatibility.md): how it is proven that Cargohold behaves like Payload
- [Plan](docs/plan.md): what Cargohold is, and the order of work
- [Work areas](docs/areas/README.md): who builds what, and the rules for working in parallel
- [Contracts](docs/contracts.md): the interfaces all areas share
- [Release](docs/release.md): what a release contains and how to check a download

## License

[MIT](LICENSE)
