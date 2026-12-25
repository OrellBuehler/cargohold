# First slice

Builds one collection with text fields through the whole system, to prove the contracts before eight areas build on them.

| | |
| --- | --- |
| Stage | 1 |
| Owns | For its duration: a thin path in `crates/cargohold`, `crates/app`, `crates/http`, `crates/local-api`, `crates/hooks`, `crates/ops-read`, `crates/ops-write`, `crates/sql` and `crates/db-postgres`<br>Afterwards each crate belongs to its area |
| Starts after | [Contracts](contracts.md), [Test harness and CI](test-harness.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [2. Documents and queries](../contracts.md#2-documents-and-queries), [3. Storage](../contracts.md#3-storage), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations), [7. Server under test](../contracts.md#7-server-under-test) |
| Needed by | [App definition](app-definition.md), [Port tool](port-tool.md), [Web and REST](web-and-rest.md), [Hooks and Local API](hooks-and-local-api.md), [Write path](write-path.md), [Read path](read-path.md), [Postgres](postgres.md), [Login and access](login-and-access.md) |

## State

Done. Each area page of stage 2 says what exists of its crates and what is missing.

- The app of `collections-rest` is ported in `crates/testapps`. Five of its tests on create and find pass, `should create` was the chosen one. They run in CI.
- Payload reads the rows that Cargohold wrote and the other way round, for text, numbers, groups, relationships, points and users with a password. With `mixed`, both take turns on one database.
- The slice is thicker than planned. The tests of a suite start with stored data, and here that is a user with a password, relationships and a point. So login fields, password hashes, relationship tables and points are part of it.
- What does not exist answers "not implemented" with status 501. Look for `not_implemented` in a crate to find the places.

## Work, in this order

1. A collection `posts` with two text fields, one `beforeChange` hook and one access rule, written in Rust.
2. Table creation on Postgres with the same names and types as Payload.
3. Create and find through the Local API and REST.
4. One test from Payload's `collections-rest` suite through the harness, with its config ported by hand.

## Done when

- The chosen test passes in CI against Cargohold.
- Payload can read the rows that Cargohold wrote, and the other way round.
- Each crate has a short note at the top of its area page on what exists and what is missing.

## Watch out

- Keep it thin. Anything beyond the path above belongs to the next stage.

## Read in Payload

- [`test/collections-rest`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/test/collections-rest)
- [`packages/payload/src/collections/operations/create.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/create.ts)
- [`packages/payload/src/collections/operations/find.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/find.ts)
- [`packages/drizzle/src/schema/buildRawSchema.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/drizzle/src/schema/buildRawSchema.ts)
