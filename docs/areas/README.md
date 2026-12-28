# Work areas

The work is split into 24 areas. Each has one owner at a time and its own folders, so that work on several areas does not collide. Each page says what the area owns, which [contracts](../contracts.md) it uses, what to do in which order, and how it is proven done.

| Stage | Area | Owns | Starts after |
| --- | --- | --- | --- |
| 0 Foundation | [Contracts](contracts.md) | `crates/contracts`, `Cargo.toml` | Can start now |
| 0 Foundation | [Test harness and CI](test-harness.md) | `compat/`, `.github/`, `deny.toml` | Can start now |
| 1 First slice | [First slice](first-slice.md) | A thin path through nine crates | Contracts, Test harness and CI |
| 2 Core | [App definition](app-definition.md) | `crates/cargohold`, `crates/app`, `crates/cli`, `crates/translations` | First slice |
| 2 Core | [Port tool](port-tool.md) | `crates/port`, `crates/js`, `crates/replay`, `packages/recorder` | First slice |
| 2 Core | [Web and REST](web-and-rest.md) | `crates/http` | First slice |
| 2 Core | [Hooks and Local API](hooks-and-local-api.md) | `crates/hooks`, `crates/local-api` | First slice |
| 2 Core | [Write path](write-path.md) | `crates/fields`, `crates/ops-write` | First slice |
| 2 Core | [Read path](read-path.md) | `crates/query`, `crates/ops-read` | First slice |
| 2 Core | [Postgres](postgres.md) | `crates/sql`, `crates/db-postgres` | First slice |
| 2 Core | [Migrations](migrations.md) | `crates/migrate` | Tables from Postgres |
| 2 Core | [Login and access](login-and-access.md) | `crates/auth` | First slice |
| 3 Breadth | [Versions and globals](versions-and-globals.md) | `crates/versions` | Write path, Read path |
| 3 Breadth | [GraphQL](graphql.md) | `crates/graphql` | Read path |
| 3 Breadth | [Files](files.md) | `crates/files`, `crates/images`, `crates/cloud-storage` | Write path |
| 3 Breadth | [Jobs and services](jobs-and-services.md) | `crates/services` | Write path |
| 3 Breadth | [Panel, server side](panel-server.md) | `crates/panel` | Write path, Read path, Login and access |
| 3 Breadth | [Panel, browser side](panel-browser.md) | `packages/panel` | Contracts |
| 3 Breadth | [SQLite](sqlite.md) | `crates/db-sqlite` | Postgres |
| 4 Completion | [MongoDB](mongodb.md) | `crates/db-mongodb` | Postgres |
| 4 Completion | [Rich text](rich-text.md) | `crates/richtext` | Read path, Write path, Panel, server side, Panel, browser side |
| 4 Completion | [Official plugins](official-plugins.md) | `crates/plugins` | Versions and globals, Files, Jobs and services, Panel, server side |
| 4 Completion | [Monitoring](monitoring.md) | `crates/monitoring` | Web and REST, Jobs and services |
| 4 Completion | [Speed and first release](speed-and-release.md) | `bench/`, `examples/`, `docs/` | Rich text, Official plugins, MongoDB, SQLite |

## Rules

1. **Stay in your folders.** An area edits only what it owns, its own page here, `compat/pass/<area>.txt` and the test apps of its suites in `crates/testapps`.
2. **Contracts change on their own.** A contract change is a small pull request that merges before the work that needs it.
3. **Dependencies come on their own.** A new dependency is a small pull request with its version in `[workspace.dependencies]`. It has to pass the memory and supply chain checks. If it contains `unsafe`, the same pull request lists it with a reason.
4. **Pass lists only grow.** Add each test that passes. Take one out only when the test itself was wrong, and say why.
5. **Do not wait.** Until a neighbour is ready, work against the stub from the contracts.
6. **Merge often.** Keep pull requests small, start them from the latest `main` and merge when CI is green. Main always builds.
7. **Lockfile conflicts** are solved by taking `main`'s `Cargo.lock` and running `cargo check` again.
8. **Copy Payload's behaviour,** including behaviour that looks odd, unless it is a security problem. Differences are written down on the area's page.

## Crates

`crates/cargohold` is the library that apps depend on. It brings the other crates together. Folders are named `crates/<name>`, the packages `cargohold-<name>`. A new crate is fine when an area needs one, as long as its page lists it.
