# Plan

Cargohold is a headless CMS in Rust that existing [Payload](https://github.com/payloadcms/payload) 4 apps can move to. An app is translated to Rust once and then checked against the original. The server runs no JavaScript.

- [contracts.md](contracts.md): the seven interfaces that all areas share
- [areas/](areas/README.md): the work, split into 24 areas, with the rules for working in parallel
- [compatibility.md](compatibility.md): how compatibility is proven, and which test suite belongs to which area

## Decisions

Settled on 25 December 2026.

| Decision | Choice |
| --- | --- |
| Payload version to match | Version 4, pinned to commit `c3bb921` (4.0.0-beta.15). Version 3 apps first run Payload's own [upgrade to version 4](https://github.com/payloadcms/payload/blob/main/docs/migration-guide/v4.mdx) |
| An app's own code | Ported to Rust. No JavaScript process on the server |
| Memory safety | No C or C++ is compiled or linked. No `unsafe` in our own code. Dependencies may use `unsafe` Rust after review. HTTPS uses [Graviola](https://github.com/ctz/graviola), whose assembly is formally verified |
| Admin panel | Payload's React panel as plain browser files, built with [Bun](https://bun.com). It gets its data from the Rust API |
| First database | Postgres, then SQLite, then MongoDB |
| Acceptance apps | Payload's website template on Postgres, then its ecommerce template |
| Licence | MIT |

When something is not covered here, do what Payload does at the pinned commit. Where that is not possible, take the simplest option and write it down on the area's page.

## How an app is ported

Porting happens once, on a developer's machine. The database, uploaded files, `PAYLOAD_SECRET` and user passwords stay as they are.

1. **Read.** `cargohold port` runs the original config once under Payload and saves the finished config as data. This step needs Node, the server never does.
2. **Convert the data model.** Collections, globals, fields, labels, indexes and languages become Rust files with the same names as the originals.
3. **Convert the functions.** Short functions are translated by rules. Each longer one becomes a Rust stub with the original TypeScript beside it, for a coding agent or a person to fill in.
4. **Swap the plugins.** Payload's official plugins get Rust versions. Community plugins are listed as work to do.
5. **Check.** Each function must reproduce recorded examples. Then the original and the ported app answer the same requests side by side.

| Part of the app | After the port | Who does it |
| --- | --- | --- |
| Collections, globals, fields, languages | Rust source | Tool |
| Short access rules, conditions, default values | Rust functions | Tool |
| Hooks, validation, endpoints and jobs with real logic | Rust functions | Coding agent, reviewed by a person |
| npm packages used by hooks | A Rust library, or a direct web request | Coding agent, from a list the tool makes |
| Custom React components in the panel | Stay React. Parts that ran on the server ask a Rust endpoint instead | Coding agent, reviewed by a person |
| Migrations | Applied ones stay recorded. SQL is carried over, code in them is translated | Tool and coding agent |
| Direct database access (Drizzle, Mongoose) | SQL or MongoDB queries in Rust | Coding agent |
| The website | Stays in its framework and calls Cargohold through Payload's REST package | Tool, then a person |
| Resized images | Same sizes and formats, not the same bytes | Nothing to do |

Custom database adapters, imports from `payload/internal`, and hosting on Vercel or Cloudflare Workers do not carry over.

## Architecture

An app is a Rust project that uses Cargohold as a library and compiles to one program.

```mermaid
flowchart TB
    panel[Admin panel in the browser] --> web
    clients[API clients] --> web
    site[Your website, any framework] --> web
    subgraph program[One compiled Rust program]
        web[Web server<br>REST, GraphQL, login, panel files]
        ops[Operations<br>access, validation, hook order, versions]
        app[Your app, ported to Rust<br>fields, access rules, hooks, jobs]
        store[Storage layer<br>same tables as Payload]
        files[Files and jobs<br>image sizes, queues, email]
        web --> ops
        ops <--> app
        ops --> store
        ops --> files
    end
    store --> db[(Postgres, SQLite, MongoDB)]
    files --> disk[(Disk, S3, Google, Azure)]
```

A collection could look like this. The [first contract](contracts.md#1-app-definition) settles the exact form.

```rust
pub fn posts() -> Collection {
    Collection::new("posts")
        .drafts(true)
        .read_access(logged_in_or_published)
        .field(text("title").required())
        .field(relationship("author", "users"))
        .before_change(set_published_at)
}

fn logged_in_or_published(args: AccessArgs) -> Access {
    match args.user() {
        Some(_) => Access::Allow,
        None => Access::Where(field("_status").equals("published")),
    }
}
```

- **Start time and memory.** A small Rust test server connected to Postgres and answered 50 to 58 ms after starting, using 6.6 MB. A blank Payload app takes 1.0 to 1.6 s and 330 to 500 MB. Cargohold does more than the test server, so it will land in between.
- **Editing.** Every config change needs a rebuild. That took 0.5 to 0.8 s in the test server and grows with the app, so CI keeps a limit on it.
- **Supply chain.** The server runs no npm package. A blank Payload app installs 544 to 560 of them.
- **No wall around app code.** Hooks run inside the same program, so a bad library there has full access. New apps therefore start with the same dependency checks as this repository.

### Admin panel

In Payload the server draws parts of the panel in JavaScript. Cargohold replaces that with JSON requests: Rust computes form state, lists, permissions and document views, and Payload's React code draws them in the browser. Payload has 15 such server functions, and about 27 component files that run only on the server and need rewriting.

Bun installs the packages and bundles the panel. Releases contain the finished files, so an app without its own React components never needs Bun. Bun contains C and C++, but it runs only at build time and no part of it ends up in the program.

A trial with Payload's published packages worked for login and for editing a document with rich text. Navigation, dashboard, lists, uploads and versions are untested.

### Libraries

Everything here except MongoDB and GraphQL was built together with the C compiler switched off.

| Need | Choice | State |
| --- | --- | --- |
| Web server | `hyper` | Mature, no C. Routes come from the config in Payload's order, so a router such as `axum` adds nothing |
| Postgres | `tokio-postgres` | Mature, no C |
| SQLite | [Turso](https://github.com/tursodatabase/turso), SQLite rewritten in Rust | Young. Some SQL features are missing |
| MongoDB | The official driver | Does not build without an encryption library that contains C. Needs a change or a fork |
| HTTPS | `rustls` with `rustls-graviola` | Very new |
| Passwords, tokens | RustCrypto crates | No C |
| Images | `image`, `fast_image_resize`, `moxcms`, `jpeg-encoder`, `heifer` with `heifer-webp-enc` and `heifer-av1-enc` | No C. SVG files are stored as they are, as in Payload, so no SVG crate is needed. `jpeg-encoder` is based in part on the work of the Independent JPEG Group. `ravif` is out, because it depends on an abandoned crate, and `zenwebp`, because its licence is the AGPL |
| File storage | `object_store` with its `*-base` features | No C with these features |
| Email | `lettre` | No C |
| GraphQL | Our own parser and executor | `async-graphql` needs a C toolchain at build time |
| Monitoring | The official `opentelemetry` crates, our own client for Sentry | No C with OTLP over HTTP |
| Reading TypeScript | `oxc` | Port tool only |

## Order of work

```mermaid
flowchart TB
    s0["0 Foundation: contracts, test harness"]
    s1["1 First slice: one collection, end to end"]
    s2["2 Core: 9 areas at once"]
    s3["3 Breadth: 7 areas at once"]
    s4["4 Completion: 4 areas or more"]
    s5["First release"]
    s0 -->|seven contracts merged, harness runs real Payload| s1
    s1 -->|one Payload test passes with its config in Rust| s2
    s2 -->|create, read, update and delete suites pass on Postgres| s3
    s3 -->|blank template, ported to Rust, works with its admin panel| s4
    s4 -->|website template on Postgres answers like the original| s5
```

The stages are the usual order, not a gate for single areas. An area starts as soon as the areas it depends on are far enough, as listed on its page.

The website template needs rich text and five official plugins, so it can only be checked at the end.

## Risks

| Risk | What we do about it |
| --- | --- |
| A translated function differs in small ways, such as dates, empty values or rounding | Recorded examples and the side by side check. A small helper library copies JavaScript's rules where they matter |
| Payload 4 is still changing | Pin one beta. A scheduled check compares each new beta and lists what changed |
| The original app changes while it is being ported | Port from one fixed commit, then port the few later changes before switching over |
| Community plugins have no Rust version | The port tool lists them first, so the effort is known before starting |
| Rebuilds get slow in large apps | App code is its own small crate, and CI limits rebuild time |
| Turso and Graviola are young | Postgres comes first. HTTPS can sit behind a proxy |
| The MongoDB driver needs a change | Offer the change to its maintainers early, and keep a fork as a fallback |
