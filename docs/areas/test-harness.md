# Test harness and CI

Runs Payload's own tests against real Payload and against Cargohold, and runs every check on every pull request.

| | |
| --- | --- |
| Stage | 0 |
| Owns | `compat/`, except the folders in `compat/apps/` and the files in `compat/pass/`<br>`.github/`<br>`deny.toml` |
| Starts after | Nothing, it can start now |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [7. Server under test](../contracts.md#7-server-under-test) |
| Needed by | [First slice](first-slice.md) |

## Work, in this order

1. CI for the Rust workspace, with the checks in [compatibility.md](../compatibility.md#checks-on-every-pull-request). Start here, because every other area needs it.
2. Download Payload at the pinned commit, install it with Bun and run its suites against real Payload. Record that result as the reference.
3. Write the package that stands in for `payload` in the tests. `getPayload` starts the Cargohold test server. Local API calls and `createTestRequestHandler` go to it over HTTP.
4. Add the pass lists: a test in a list that fails stops the merge, and a list may only grow.
5. Add the side by side runner: the same requests to both servers, then a comparison of status, headers, body and stored rows.
6. Add the back and forth runner: Payload and Cargohold take turns on one database.
7. Add the nightly run: random-input tests and the full suites on all databases.

## Done when

- Real Payload passes the suites through the harness, apart from failures written down with a reason.
- A pull request that breaks a listed test cannot merge.
- A new C dependency, a new `unsafe` block or a disallowed licence stops the merge.

## Watch out

- The test database needs the PostGIS extension. Suites with point fields fail without it.
- Tests that replace hooks while running cannot cross into Rust. List them as adapted or excluded, with the reason.
- Payload's tests run on Node through Vitest, also after an install with Bun.
- Do not commit Payload's code. Files derived from it, such as ported test configs, keep its copyright notice in `compat/apps/NOTICE`.

## Read in Payload

- [`test/__helpers/shared`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/test/__helpers/shared)
- [`test/__setup`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/test/__setup)
- [`packages/payload/src/index.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/index.ts)
- [`packages/sdk/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/sdk/src)
- [`.github/workflows/main.yml`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/.github/workflows/main.yml)
