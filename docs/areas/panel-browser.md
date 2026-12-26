# Panel, browser side

Ships Payload's React panel as plain browser files that talk to the Rust API.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `packages/panel` |
| Starts after | [Contracts](contracts.md) |
| Contracts | [6. Panel data](../contracts.md#6-panel-data) |
| Needed by | [Rich text](rich-text.md) |

## State

- **There:** the whole panel, the build step for an app's own components, and a stand-in for the server. The [readme of the package](../../packages/panel/README.md) says how to build and test it, and which component names and props the server can send.
- **Server components of an app** run in the browser. The build stops until the app marks each of them with `browserSafe`, because everyone can read the code of the panel. `build.ts --list` gives the check as JSON for the [port tool](port-tool.md).
- **With Cargohold behind it:** `compat/pass/browser/panel-browser.txt` lists the 629 browser tests that pass. `bun packages/panel/e2e.ts --server cargohold --pass <file>` runs them.
- **Missing:** 2 tests of `a11y` wait for the MCP [plugin](official-plugins.md).
- **Left out:** `packages/panel/excluded.toml` lists the tests with a reason each. `trailing-slash` and `admin-bar` have no passing test. `v4` passes only with MongoDB, because Postgres refuses its seed data.
- **For the server side:** `packages/panel/reference.sh fields --port 3000` starts real Payload with one of its test apps. `GET /_serverFn/layout`, `POST /_serverFn/page` and `POST /_serverFn/server-function` answer there with the JSON that Cargohold has to send below `/api/panel`.

## Work, in this order

1. The Bun project: fixed Bun version, frozen lockfile, `ignoreScripts`, `exact`, a 7 day `minimumReleaseAge`, and DOMPurify overridden to 3.5.0 or later.
2. Start page, router and login.
3. Document view with all field types.
4. Navigation, dashboard, lists, versions, account and the other views. These contain most of the roughly 27 server-only component files that need rewriting.
5. A build step for an app's own React components.
6. Payload's browser tests, against real Payload first and Cargohold later.

## Done when

- The panel makes no request that needs JavaScript on the server.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `admin` | 0 | 295 |
| `admin-bar` | 0 | 1 |
| `admin-root` | 2 | 13 |
| `admin-routing` | 7 | 8 |
| `a11y` | 0 | 60 |
| `base-path` | 0 | 4 |
| `trailing-slash` | 0 | 6 |
| `server-url` | 0 | 2 |
| `bulk-edit` | 0 | 26 |
| `embed` | 0 | 2 |
| `field-error-states` | 0 | 13 |
| `field-perf` | 0 | 0 |
| `group-by` | 0 | 45 |
| `i18n` | 0 | 8 |
| `v4` | 0 | 4 |

## Watch out

- Every rendered component arrives as an `Element`, described in [contract 6](../contracts.md#6-panel-data). One function that looks up the component and turns nested elements into React covers all answers.
- Until the server side is ready, real Payload stands in for it. `packages/panel/reference` starts a config of Payload's `test` folder and answers in the form of contract 6, and `packages/panel/e2e.ts` runs Payload's browser tests against that.
- The server sends data, and the browser runs Payload's own code on it: texts, dates, headings, tables and the comparison of versions. Only what the app defines itself comes as an element.
- Payload runs its browser tests on MongoDB, and many of them need it. They also need the full Chromium. The headless shell fails tests for focus and file choosers.
- The packages are at 4.0.0-canary.20261219. npm's proof of origin names the pinned commit for them, while the published 4.0.0-beta.15 is slightly older. `packages/panel/excluded.toml` names all tests that are left out.
- `@payloadcms/ui` needs React 19.3.1 or later. Bun installs older versions without an error.
- The build must replace `process.env`, and the views need `EntityVisibilityProvider` and `ActionsProvider` around them.
- Reuse Payload's published packages. Copy a component only when it has to change, and keep the licence notice.

## Read in Payload

- [`packages/ui/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/ui/src)
- [`packages/tanstack-start/src/adapters/router.tsx`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/tanstack-start/src/adapters/router.tsx)
- [`packages/next/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/next/src)
