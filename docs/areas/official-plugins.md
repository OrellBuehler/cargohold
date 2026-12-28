# Official plugins

Provides Rust versions of Payload's official plugins.

| | |
| --- | --- |
| Stage | 4 |
| Owns | `crates/plugins`, one folder for each plugin |
| Starts after | [Versions and globals](versions-and-globals.md), [Files](files.md), [Jobs and services](jobs-and-services.md), [Panel, server side](panel-server.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations), [6. Panel data](../contracts.md#6-panel-data) |
| Needed by | [Speed and first release](speed-and-release.md) |

## State

| Plugin | Module of `cargohold::plugins` |
| --- | --- |
| Ecommerce | `ecommerce` |
| Form builder | `form_builder` |
| Import and export | `import_export` |
| MCP | `mcp` |
| Multi-tenant | `multi_tenant` |
| Nested docs | `nested_docs` |
| Redirects | `redirects` |
| Search | `search` |
| Sentry | `sentry` |
| SEO | `seo` |
| Stripe | `stripe` |

```rust
use cargohold::plugins::redirects::{RedirectsOptions, redirects_plugin};

config.plugin(redirects_plugin(
    RedirectsOptions::new()
        .collections(["pages"])
        .overrides(|collection| collection.after_change(revalidate_redirects)),
))
```

- **Options** have the names of Payload's. The `options!` macro writes the struct and its setters.
- **Overrides** of a collection, such as `overrides`, `searchOverrides` and `formOverrides`, are one function. It gets the plugin's collection and returns the changed one.
- **Fields** that a plugin exports, such as `MetaTitleField` and `parentField`, are functions that return a `FieldBuilder`. The blocks of the form builder are functions that return a `Block`.
- **Texts:** `bun crates/plugins/update.ts` copies them from Payload's packages to `crates/plugins/translations`. `--check` only compares.
- **Components** are those of Payload's packages, by their name. The panel's build takes them from the app's `node_modules`. A component that Payload renders on its server, such as the tenant selector's provider, gets its data through [`load_component_data`](../contracts.md#data-for-components) and has a replacement in `packages/panel/plugins.ts`.
- **Stripe's client** is our own. `Stripe::call("prices.retrieve", ["price_1".into()])` takes the names and arguments of Stripe's Node.js library. `update.ts` reads the methods and their addresses from that library and writes `crates/plugins/src/stripe/methods.json`.
- **Sentry's client** is our own too. `SentryOptions::dsn` sends errors to Sentry. An app that has its own client gives it to `capture_exception`. Errors outside of requests are for the `sentry` feature of [Monitoring](../monitoring.md), which leaves the ones that the plugin sent alone.
- **MCP's server** is our own as well, with JSON answers and without sessions. It speaks all versions of the protocol that Payload's library does. `crates/plugins/src/mcp/tools.json` holds the tools with their texts and schemas, written by `update.ts`. The tools share the reading of arguments with the command line, `DataCall` in `crates/app/src/data.rs`.
- **MCP over stdin and stdout** is a command of the app itself: `app payload-mcp`, with `PAYLOAD_MCP_AUTHORIZATION` for the login. `PAYLOAD_MCP_OVERRIDE_ACCESS=true` skips access rules.
- **Import and export** reads and writes CSV itself, with the rules of the two libraries that Payload uses. A download is sent while the documents are read. Functions of a field (`before_export`, `before_import`, `disable_import_export`) come with the trait `ImportExportField` for every field.

## Differences from Payload

- A block given to the form builder under the name of one of its own blocks replaces it. Payload merges the two.
- `beforeSync` of search may return `None` for "unchanged", and `handlePayment` of the form builder `None` for the same.
- Search: a document is saved even when its search entry cannot be. In Payload the failed entry also undoes the document itself, and an update still answers with status 200. This happens in MongoDB with `locale=all`, because it refuses a title without languages.
- Multi-tenant takes its own names for collections and fields from one value, `Tenancy`. The helpers take it instead of a list of names.
- The sync of Stripe names a resource once, `StripeResource::Customers`, not twice.
- Stripe takes both a handler for all events, `webhooks`, and handlers for single ones, `webhook`. `stripe_url` is new, for tests against another server.
- Stripe's `files.create` and `quotes.pdf` are missing, since both need more than JSON. The option `host` of a call is ignored, so that no one can send the secret key to another server.
- Ecommerce takes the slug of the customers as `customers_slug` and the payment methods as `payment_methods`. `inventory` only switches it on or off, since Payload does not use its `fieldName`. Overrides cannot be asynchronous.
- Ecommerce checks at the start that the app gives all required access functions. Payload fails when the first one is called.
- Ecommerce's Stripe adapter has no `publishableKey` and no `appInfo`: only the browser needs the first, and the second only names the app to Stripe.
- An MCP tool, prompt or resource without a handler or description stops the start with an error.
- MCP takes input and output schemas as JSON Schema. A custom resource has no `list` and no `complete` function, and a handler gets no `serverContext`.
- The addresses that MCP's sign-in sends the browser to include the app's base path.
- Import and export: the hooks `before` and `after` are options of `ExportOptions` and `ImportOptions`, without `hooks` around them. Overrides cannot be asynchronous.
- Export: with a limit above the batch size, the last batch holds the documents that come next. Payload repeats some and misses others. A download as JSON stays valid when `before` returns no rows for the first batch.
- Export: ids and references inside lists, blocks and groups are written like those at the top. Payload writes the whole document there. The preview leaves out disabled fields, as the file does. The id of a block is one column, not two with the same name.
- Import: an empty place in a list is left out, not `null`. In the functions of a CSV import, `data` and `sibling_doc` hold the row as it is in the file, and only `sibling_data` changes.
- Import and export: the job is saved together with the document. When that fails, the request fails too.
- `beforeEmail` gets the emails as `EmailMessage`, the type that `send_email` takes.

## Tests that cannot pass as they are

| Payload's test | Instead |
| --- | --- |
| `plugin-ecommerce`, 4 tests of authors, languages and settled payments | They read or replace parts of the running JavaScript. `crates/plugins/tests/ecommerce.rs` and `crates/plugins/src/ecommerce/payments/stripe/settlement.rs` |
| `plugin-form-builder`, 24 tests that call functions of the package directly | The tests in `crates/plugins/src/form_builder/html.rs` |
| `plugin-form-builder`, should link internal links in sent emails when defaultDepth is 0 | It replaces `sendEmail` in the running JavaScript. `crates/plugins/tests/form_builder.rs` |
| `llm-instructions`, 14 tests that replace access rules, hooks or labels, or ask for a language | They change parts of the running JavaScript. `crates/plugins/tests/llm_instructions.rs` |
| `plugin-mcp`, 39 tests of sign-in, plugin access, `overrideAccess` and passed arguments | They change the plugin's options, watch functions or set `NODE_ENV` in the running JavaScript. `crates/plugins/tests/mcp.rs` |
| `plugin-import-export`, 39 tests of hook arguments, disabled fields and the finished config | They watch functions or change the config in the running JavaScript, or only read it. `crates/plugins/tests/import_export.rs`, `crates/plugins/src/import_export/tests.rs` and `compat/run.ts config` |
| `plugin-multi-tenant`, should use update access for validation when an access result callback is configured | It replaces a function in the running JavaScript. `crates/plugins/tests/multi_tenant.rs` |
| `plugin-multi-tenant`, 12 browser tests | They need text ids, or delete tenants that users still have. Real Payload fails them on Postgres too. See `packages/panel/excluded.toml` |
| `plugin-stripe`, 2 tests with a replaced Stripe library | `crates/plugins/tests/stripe.rs`, with a server that answers like Stripe |

## Work, in this order

1. First the five that the website template uses: SEO, redirects, nested docs, search, form builder.
2. Then ecommerce, for the second acceptance app.
3. Then import and export, multi-tenant, MCP with its instructions collection, Stripe and Sentry.

## Done when

- Each plugin's suite passes, and its collections and fields equal Payload's.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `plugin-seo` | 22 | 9 |
| `plugin-redirects` | 3 | 3 |
| `plugin-nested-docs` | 20 | 5 |
| `plugin-search` | 23 | 0 |
| `plugin-form-builder` | 57 | 18 |
| `plugin-ecommerce` | 35 | 9 |
| `plugin-import-export` | 273 | 51 |
| `plugin-multi-tenant` | 28 | 49 |
| `plugin-mcp` | 165 | 1 |
| `llm-instructions` | 40 | 2 |
| `plugin-stripe` | 7 | 0 |
| `plugin-sentry` | 0 | 0 |

## Watch out

- Each plugin is independent, so this area can split into up to 11 parallel pieces.
- `plugin-cloud-storage` belongs to [Files](files.md).
- Redirects, Sentry and nested docs are small. Import and export, and ecommerce, are the largest.
- The 229 tests of `plugin-import-export` that pass on Postgres pass on SQLite too, but are not on its list: a debug build needs about 17 seconds for each. With a release build (`CARGOHOLD_TESTAPP`) all of them take 8 minutes.

## Read in Payload

- `packages/plugin-*`
- [`packages/payload/src/llm-instructions`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/llm-instructions)
