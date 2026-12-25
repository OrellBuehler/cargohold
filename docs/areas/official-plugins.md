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
| Form builder | `form_builder` |
| Nested docs | `nested_docs` |
| Redirects | `redirects` |
| Search | `search` |
| SEO | `seo` |

Missing: ecommerce, import and export, multi-tenant, MCP, Stripe and Sentry.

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
- **Components** are those of Payload's packages, by their name. The panel's build takes them from the app's `node_modules`.

## Differences from Payload

- A block given to the form builder under the name of one of its own blocks replaces it. Payload merges the two.
- `beforeSync` of search may return `None` for "unchanged", and `handlePayment` of the form builder `None` for the same.
- `beforeEmail` gets the emails as `EmailMessage`, the type that `send_email` takes.

## Tests that cannot pass as they are

| Payload's test | Instead |
| --- | --- |
| `plugin-form-builder`, 24 tests that call functions of the package directly | The tests in `crates/plugins/src/form_builder/html.rs` |
| `plugin-form-builder`, should link internal links in sent emails when defaultDepth is 0 | It replaces `sendEmail` in the running JavaScript. `crates/plugins/tests/form_builder.rs` |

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

## Read in Payload

- `packages/plugin-*`
- [`packages/payload/src/llm-instructions`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/llm-instructions)
