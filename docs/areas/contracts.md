# Contracts

Writes the seven shared interfaces as Rust types with stub implementations, so that every other area can compile against them.

**State:** interfaces 1 to 6 are in `crates/contracts`, together with an in-memory database. [Its README](../../crates/contracts/README.md) explains how the code is put together. The program for interface 7 is `cargohold-testapp` in `crates/testapps`. It answers changes to a running config with 400, until an area needs them. The options `bin`, `cli`, `telemetry`, `logger`, `localAPI` and `importMap` are left out, the README says why.

| | |
| --- | --- |
| Stage | 0 |
| Owns | `crates/contracts`<br>`Cargo.toml`, `rust-toolchain.toml` and the workspace lint settings<br>`crates/testapps`, except the folders of the suites |
| Starts after | Nothing, it can start now |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [2. Documents and queries](../contracts.md#2-documents-and-queries), [3. Storage](../contracts.md#3-storage), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations), [6. Panel data](../contracts.md#6-panel-data), [7. Server under test](../contracts.md#7-server-under-test) |
| Needed by | [First slice](first-slice.md), [Panel, browser side](panel-browser.md) |

## Work, in this order

1. Keep the workspace small: shared versions in `[workspace.dependencies]`, `unsafe_code = "forbid"`, a pinned stable toolchain, one crate for each part of the system.
2. Write the seven contracts in the order of [contracts.md](../contracts.md). The first version of 1 to 6 is one pull request, because the types refer to each other.
3. Give every trait a stub that returns a clear "not implemented" error, so that dependent crates compile and can test against it.
4. Add an in-memory storage stub that the hooks, operations and panel areas can use before Postgres is ready.

## Done when

- All seven contracts are on main.
- The code example in [plan.md](../plan.md#architecture) compiles.
- The [first slice](first-slice.md) passes without a change to a contract, or the change is merged.

## Watch out

- Later contract changes stay small, get their own pull request and merge before the work that needs them.
- App functions are async, `Send + Sync`, and must be storable in a config that is shared between requests.

## Read in Payload

- [`packages/payload/src/collections/config/types.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/config/types.ts)
- [`packages/payload/src/fields/config/types.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/fields/config/types.ts)
- [`packages/payload/src/database/types.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/database/types.ts)
- [`packages/payload/src/types/index.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/types/index.ts)
- [`packages/payload/src/errors`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/errors)
- [`packages/ui/src/serverFunctions/registry.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/ui/src/serverFunctions/registry.ts)
