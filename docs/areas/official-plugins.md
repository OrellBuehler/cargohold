# Official plugins

Provides Rust versions of Payload's official plugins.

| | |
| --- | --- |
| Stage | 4 |
| Owns | `crates/plugins`, one folder for each plugin |
| Starts after | [Versions and globals](versions-and-globals.md), [Files](files.md), [Jobs and services](jobs-and-services.md), [Panel, server side](panel-server.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations), [6. Panel data](../contracts.md#6-panel-data) |
| Needed by | [Speed and first release](speed-and-release.md) |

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
