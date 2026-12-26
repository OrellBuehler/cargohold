# Test harness and CI

Runs Payload's own tests against real Payload and against Cargohold, and runs every check on every pull request.

| | |
| --- | --- |
| Stage | 0 |
| Owns | `compat/`, except the files in `compat/pass/`<br>`.github/`<br>`deny.toml` |
| Starts after | Nothing, it can start now |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [7. Server under test](../contracts.md#7-server-under-test) |
| Needed by | [First slice](first-slice.md) |

## State

How to use the harness is in [compat/README.md](../../compat/README.md). Real Payload passes 4,760 tests through it on Postgres, 4,690 on SQLite and 4,713 on MongoDB, and fails none, so `excluded.toml` is empty. The tests that Payload itself skips on a database, or marks as todo, are listed in `compat/reference/<database>.skipped.txt`.

On Postgres 3,725 of the 4,760 tests can pass on Cargohold unchanged. The other 1,035 are in `compat/unreachable/postgres`: about half only test JavaScript functions of Payload, the rest replace hooks, functions or the clock while they run. The area that owns a suite covers them with Rust tests.

## Work, in this order

1. Done: CI with the checks in [compatibility.md](../compatibility.md#checks-on-every-pull-request).
2. Done: download Payload at the pinned commit, install it with Bun and record what passes on real Payload.
3. Done: the stand-in for `payload` in the tests. `getPayload` starts the Cargohold test server. Local API calls and `createTestRequestHandler` go to it over HTTP.
4. Done: the pass lists. A test in a list that fails stops the merge, and a list may only grow.
5. Done: side by side. A suite runs on both, then every answer, stored row and table is compared.
6. Done: back and forth. Payload and Cargohold take turns on one database.
7. Done: the full suites on the newest Payload beta every Monday, in `newest-payload.yml`. The run fails when a test of the reference is gone, new or fails. `bun compat/run.ts update` and `lock` then move the pin.
8. Done: the full suites on Postgres, SQLite and MongoDB every night, in `nightly.yml`.
9. Done: random reads to both on one database, and random writes with rich text and files to both on a database each, every night, in `random.yml`. The run fails as long as an answer differs, except for the differences that an area has decided on and listed in `compat/random.toml`.
10. Done: Payload's browser tests of the panel every night, in `nightly.yml`.
11. Done: the browser tests listed in `compat/pass/browser` against Cargohold every night, in `nightly.yml`.
12. Done: random reads, writes and logins on collections with login, every night, in `random.yml`.
13. Done: random queries and mutations over GraphQL, checks of documents and of access, every night, in `random.yml`.
14. Done: random writes to the storages in the cloud, every night, in `random.yml`.
15. Done: random requests on SQLite and MongoDB too, every night, in `random.yml`.

## Done when

- Real Payload passes the suites through the harness, apart from failures written down with a reason.
- A pull request that breaks a listed test cannot merge.
- A new C dependency, a new `unsafe` block or a disallowed licence stops the merge.

## Watch out

- The test database needs the PostGIS extension. Suites with point fields fail without it.
- Tests that replace hooks while running cannot cross into Rust. List them as adapted or excluded, with the reason.
- Payload's tests run on Node through Vitest, also after an install with Bun.
- Do not commit Payload's code. Files derived from it, such as ported test configs, keep its copyright notice in `crates/testapps/NOTICE`.

## Read in Payload

- [`test/__helpers/shared`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/test/__helpers/shared)
- [`test/__setup`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/test/__setup)
- [`packages/payload/src/index.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/index.ts)
- [`packages/sdk/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/sdk/src)
- [`.github/workflows/main.yml`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/.github/workflows/main.yml)
