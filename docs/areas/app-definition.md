# App definition

Turns an app written in Rust into the same finished config that Payload would build, and gives apps a command line.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/cargohold`, the library that apps depend on<br>`crates/app`<br>`crates/cli`<br>`crates/translations`, Payload's languages, copied by `bun crates/translations/update.ts` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context) |
| Needed by | The first release |

## State

- **There:** `start(config)` in `crates/cargohold` puts all crates together. `sanitize(config)` in `crates/app` builds the finished config: plugins in order, checks with Payload's error messages, defaults, base fields, Payload's own collections (locks, preferences, migrations, jobs, query presets, LLM instructions, upload sessions), joins, folders and tags, orderable lists, dashboard widgets and login rules. All languages of Payload exist, English is the default.
- **Types:** `generate_types(config, id_type)` writes `payload-types.ts`. `input_schema` describes what a collection or global accepts, `check_input` checks data against it with Payload's messages.
- **Checked:** `bun compat/run.ts config` saves what each of Payload's 141 test apps defines, runs it through Cargohold and compares the finished configs, `payload-types.ts` and the input schemas. All are equal, apart from the exclusions listed with a reason in `compat/src/config.ts`: 22 apps change their types with functions or adapters that saved data cannot hold. `config --ported` compares what the ported apps define: 97 of 140 are equal apart from the MCP plugin. The rest waits for the other official plugins, the storage adapters and the image sizes in the ported apps. The answers in `crates/app/tests/wrong-configs.json`, `crates/app/tests/input.json` and `crates/fields/tests/schemas.json` are Payload's, and the same command checks that they still are.
- **Rust types:** `generate:rust-types` writes structs for all collections, globals and blocks to `src/generated_types.rs`. `cargohold::from_document` and `to_document` turn documents into them and back. `crates/cargohold/tests/typed` shows what they look like.
- **Command line:** `cargohold::run(config::config)` is the `main` of an app. It serves the app (`start`), and has Payload's commands with the same options, help texts, output and errors. `generate:graphQLSchema` replaces `payload-graphql generate:schema`. Commands of the app itself are added with `Config::command`. `--cron` repeats any command on a schedule. `bun crates/cli/update.ts` copies the definitions of Payload's commands and records what they print.
- **Tool:** `cargohold new <folder>` creates an app from `crates/cli/template`, with the same dependency checks as this repository. `cargohold port <Payload app> <folder>` does the same and puts [the ported app](port-tool.md) into it. `cargohold dev` builds and starts it, and again when a file changes. `cargohold build` makes the program for a server. All other commands are run by the app. `.github/scripts/template.sh` takes a new app through all of this in CI.

Choices:

- A function of an app cannot come out of a saved config, so functions are compared by place, not by what they do.
- Payload refuses an own field named `salt` or `hash` only if `auth` is an object. Here it is always refused in a collection with a login.
- Time zones: names that Node 24 knows are accepted (`crates/app/src/timezones.txt`), written in any case, and offsets.
- Fields of the type rich text get their TypeScript types from `RichTextEditor::json_schema`. The comparison plays back what Payload's editors answered.
- JSON schemas of fields can refer to parts of themselves, not to a web address: a server should not depend on another website. Payload downloads them. `credit_card`, `iban` and `jwt` are checked like all other formats.
- `payload-types.ts` ignores what no config of Payload's tests uses: `extends`, `tsEnumNames` and references to web addresses in an app's own schemas.
- Generated Rust types leave out what the config does not describe, so a document with more fields loses them on the way through a struct. `None` means "not there", and `to_document` leaves it out. To set a field to null, use a `Document`.
- `generate:importmap`, `generate:db-schema`, `run` and `build` of Payload's CLI have no counterpart in an app: there is no import map and no Drizzle schema, scripts are commands of the app, and the panel comes with Cargohold.
- `cargohold new` takes files from this repository into the program (`Cargo.lock`, the toolchain and the dependency rules), so apps start with the versions tested here. `cargo update --workspace` adds the Cargohold crates to `Cargo.lock`. Without a network that fails, and the command says so.
- `created_by()` and `updated_by()` replace `getAuthorshipFields`. `folder_field` and `tag_field` replace `createFolderField` and `createTagField`.

## Work, in this order

1. Builders for all 24 field types, collections, globals, blocks, localization and app settings.
2. Defaults, added base fields and config checks, with Payload's error messages.
3. The finished config as data, in the form the harness compares.
4. Plugins as functions from config to config, in Payload's order.
5. Generated types: Rust structs for the app and `payload-types.ts` for its website.
6. Commands: `cargohold new`, `dev` with rebuild on change, `build`, `migrate`, `generate:types`, and the ones in Payload's CLI that still make sense.
7. The app template, with the same dependency checks as this repository.

## Done when

- The finished config of every ported test app equals Payload's.
- `payload-types.ts` is identical for every ported test app.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `config` | 15 | 0 |
| `types` | 2 | 0 |
| `plugins` | 6 | 0 |
| `cli` | 78 | 0 |
| `untyped` | 0 | 0 |

## Watch out

- Order matters: Payload adds base fields such as `createdAt` at fixed places, and tables and types follow that order.

## Read in Payload

- [`packages/payload/src/config`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/config)
- [`packages/payload/src/collections/config`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/config)
- [`packages/payload/src/fields/config`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/fields/config)
- [`packages/payload/src/fields/baseFields`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/fields/baseFields)
- [`packages/payload/src/cli`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/cli)
- [`packages/payload/src/utilities/configToJSONSchema.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/utilities/configToJSONSchema.ts)
