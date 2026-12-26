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
| `lexical` | 160 | 143 |
| `lexical-mdx` | 89 | 0 |
| `live-preview` | 20 | 38 |

## Watch out

- The server half needs only the read and write path, so it can start before the panel is done.
- The website template depends on this area.
- `default_editor()` in `crates/testapps/src/defaults.rs` is the editor of Payload's `test/buildConfigWithDefaults.ts`. A test app without an editor of its own gets it.

## State

- `lexical()` takes the features of Payload's `lexicalEditor`, all of them. It checks every node type, fills defaults and runs the hooks of features and nodes.
- Hooks, access rules, defaults and documents inside links, uploads and blocks go through the same walk as all other fields, in `crates/hooks/src/fields/nodes.rs`.
- `to_html` and `to_plaintext` convert a value, `html_field` adds the HTML as a field.
- `write_markdown` and `read_markdown` of the editor convert to and from Markdown and MDX. Blocks take part with `jsx`.
- `json_schema` describes a value for `payload-types.ts`, with the types of Payload's nodes.
- `populate_graphql` fills in documents for the `depth` argument of a GraphQL field.
- `panel` describes the editor for the admin panel, `translations` its texts. The texts are in `crates/richtext/src/texts.json`.
- `code_converter` is the Markdown form of a code block, as Payload's `CodeBlock` has it.
- **Integration tests:** 238 of 269 pass and are listed in `compat/pass/rich-text.txt`. The other 31 never reach Cargohold or change a function in the running JavaScript. The file names the Rust test for each of them.
- **Browser tests:** 140 of the 143 of `lexical` pass, the other three fail with real Payload too. All 37 of `live-preview` that are not switched off pass and are listed in `compat/pass/browser/live-preview.txt`.
- **Live preview** needs nothing in Rust apart from the panel and the REST API: `@payloadcms/live-preview`, `-react` and `-vue` run in the browser and work with Cargohold unchanged. The website that the browser tests look at is `packages/panel/reference/site.tsx`.
- Missing: HTML to rich text (`convertHTMLToLexical`). No test app or template of Payload uses it, and it needs an HTML parser.

The files in `crates/richtext/tests/payload` hold the answers of Payload's own code. `bun <name>.ts` in that folder writes them again.

## Differences from Payload

- One `to_html` stands for Payload's two converters, the one that waits for documents and the one that does not.
- Indent and alignment in HTML can be switched off for all nodes only. Payload takes a list of nodes too, but then switches them off for all nodes as well.
- A block with `null` for a named tab is accepted. Payload answers with an error 500.
- After documents are filled in, the hooks for that step run once per node.
- A check of a field inside a node does not get the ID of the node as document ID.
- Markdown with a tag that is never closed or a property that cannot be read is an error. Payload answers with an empty text, and the content is lost.
- Text on the line of a block's closing tag follows the block. Payload fails there.
- An unknown node type, or a root without a type, is an error when Markdown is written. Payload answers with an empty text.
- Lists in Markdown nest 20 levels deep, and so do blocks. Deeper lists stay at level 20, deeper blocks are an error.
- Properties of a block in Markdown are read as plain JavaScript values. Payload uses the package JSOX, which also has a notation of its own for dates and byte arrays.
- `context.internal.richText` is not set in hooks. Payload keeps its working data there.
- A feature has no `dependenciesPriority`. In Payload it always ends in an error.
- The number that says when a feature was loaded counts per editor. In Payload editors share features, so the last editor decides.
- A block with an empty `admin.components` has no `_components` field.
- The settings for the panel leave out `lexical`, the default configuration of the Lexical package, because the browser has it.
- Apps cannot add their own rules for Markdown. No test app or template of Payload does.

## Read in Payload

- [`packages/richtext-lexical/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/richtext-lexical/src)
- [`packages/live-preview`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/live-preview)
