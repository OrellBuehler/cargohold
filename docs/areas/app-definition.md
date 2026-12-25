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

From the first slice:

- **There:** `start(config)` in `crates/cargohold` puts all crates together. `crates/app` runs plugins in order, picks or adds the user collection, and adds the author, time and login fields with their labels, in Payload's order.
- **Missing:** all checks of a config, globals, blocks, folders, trash and version defaults. Payload turns versions on by default, here they are off until a collection asks for them. All languages of Payload exist, English is the default. `crates/cli` is empty.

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
