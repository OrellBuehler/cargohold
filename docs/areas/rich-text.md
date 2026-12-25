# Rich text

Stores, checks, populates and edits rich text in Payload's Lexical format.

| | |
| --- | --- |
| Stage | 4 |
| Owns | `crates/richtext` |
| Starts after | [Read path](read-path.md), [Write path](write-path.md), [Panel, server side](panel-server.md), [Panel, browser side](panel-browser.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [2. Documents and queries](../contracts.md#2-documents-and-queries), [4. Request context](../contracts.md#4-request-context), [6. Panel data](../contracts.md#6-panel-data) |
| Needed by | [Speed and first release](speed-and-release.md) |

## Work, in this order

1. The document tree in Rust, with checks for every node type.
2. Links, uploads, relationships and blocks inside rich text, with their hooks and access rules.
3. Conversion to HTML, Markdown and plain text.
4. The editor settings that the panel needs, as data.
5. Live preview.

## Done when

- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `lexical` | 98 | 144 |
| `lexical-mdx` | 5 | 0 |
| `live-preview` | 20 | 39 |

## Watch out

- The server half needs only the read and write path, so it can start before the panel is done.
- The website template depends on this area.
- Until the editor exists, the test apps use `PlainEditor` in `crates/testapps/src/defaults.rs`. It stores the value unchanged and does not look at its nodes.

## Read in Payload

- [`packages/richtext-lexical/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/richtext-lexical/src)
- [`packages/live-preview`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/live-preview)
