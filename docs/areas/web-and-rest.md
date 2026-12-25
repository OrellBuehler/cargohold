# Web and REST

Serves Payload's REST API with the same paths, status codes, headers and bodies.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/http` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [2. Documents and queries](../contracts.md#2-documents-and-queries), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | The first release |

## State

- **There:** the server with HTTPS, time limits, graceful stop and logs, the router with own and built-in endpoints, all routes of collections and globals, query strings as in `qs`, route patterns as in `path-to-regexp`, JSON and multipart bodies with their limits and temporary files, a long query sent as a POST, language and locale of a request, CORS, error bodies with `afterError` hooks, the panel's start page, files and data, the Open Graph image.
- **Missing:** files that the browser sent straight to a storage provider (the `file` field with JSON in it, for [Files](files.md)).
- The login routes and `GET /access` are written in [Login and access](login-and-access.md). They reach the router through `endpoints` of the collection and the app.
- A route whose operation is missing answers 501. `compat/pass/web-and-rest.txt` lists what passes.

### The server

- `Server::default().tls(Tls::from_files("site.crt", "site.key")?).serve(listener, handler, shutdown)`. Without `tls` it speaks plain HTTP, for use behind a proxy that sends `X-Forwarded-Proto`. Only HTTP/1.1, as in Next.js. A new certificate needs a restart.
- Limits, with Node's values: 60 seconds for the headers and between two requests, 300 seconds for the whole request. On stop, running requests get 10 seconds. A JSON body can have 64 MiB, or the `request_size_limit` of uploads if that is larger.
- An answer that comes before the whole body was read, such as 413, still reaches the client: the server reads on for up to 30 seconds and 256 MiB.
- `log_to_stderr()` turns on the log. `LOG_LEVEL` is `info` unless set, and `DISABLE_LOGGING=true` turns it off, as in Payload. Errors are logged with the level from `logging_levels`.

### Where other areas hook in

- **Panel:** `Operations::panel`. Every address below the admin route answers with the start page of [contract 6](../contracts.md#6-panel-data), everything below `_panel` with a file from `Panel::file`.
- **GraphQL and other routes:** an `Endpoint` in the `endpoints` of the finished config, as the login routes do it. Own endpoints win over built-in ones with the same path.
- **Data of a request:** `read_data` reads the body into `req.data`, `req.file` and `req.files`. Built-in routes get it already, endpoints of the config call it themselves. `pick` reads known parameters from the query.

### Different from Payload

- The Open Graph image is drawn with skrifa and tiny-skia in Rust. It has Payload's layout and font, and Cargohold's logo. Characters that Roboto lacks are left out (Payload fetches a font for them from Google), and an own `admin.components.graphics.Icon` is not drawn, because it is a React component.
- A query sent as a JSON body can choose `fallbackLocale`. Payload puts the value of `depth` in its place.
- `limit` and `depth` that are no number count as 0, so there is no limit and no relationship is filled in. Payload does the same, but repeats the text in `limit` of the answer. A `page` that is no number is page 1.
- A condition without an operator, such as `where[title]=`, answers 400, as in Payload during development. Payload in production drops the condition and returns every document.
- A route parameter that is not valid percent-encoding is passed on as it is. Payload answers 500.
- In a route pattern, `(.*)` is the only custom pattern.
- Of the upload options, `limitHandler`, `debug`, `defCharset` and `defParamCharset` have no effect, `safeFileNames` takes no pattern of its own, and `parseNested` leaves names such as `photos[0]` as they are. `i64::MAX` as `request_size_limit` stands for no limit, `null` for any of the others.
- A file in `req.file` has no `md5`, `encoding`, `truncated` or `mv`.
- An address of the API works with and without a slash at the end. Next.js redirects to one of them. The panel's addresses redirect as in Next.js.
- Without `localization`, a `locale` in the query is not kept on the request.

### Compared with Payload

`crates/http/tests/multipart.json` holds what Payload's own reader makes of 72 forms. `bun multipart.ts` in that folder writes it again from the checkout in `compat/.payload`.

### Tests that cannot pass as they are

They replace a hook, a function or the database in JavaScript while they run, or never reach the server. These Rust tests check the same in their place.

| Payload's test | Rust test |
| --- | --- |
| `collections-rest`, `afterError` hook on root level and on collection level | `a_root_hook_changes_body_and_status`, `a_collection_hook_runs_before_the_root_hook` in `crates/http/tests/errors.rs` |
| `collections-rest`, API error response parser: validation details | `validation_details_stay_next_to_their_summary` |
| `collections-rest`, API error response parser: the eight with a body from an `afterError` hook | `a_root_hook_changes_body_and_status` for the body. The parser is Payload's own code in the browser. |
| `collections-rest`, TanStack server adapter | `an_answer_keeps_every_cookie` |
| `collections-rest`, bulk delete rollback | The write path, `crates/ops-write/tests/delete.rs` |
| `collections-rest`, findByID passes the incoming request on | None. The database gets the transaction and language of a request, never the request itself. |
| `collections-rest` and `sdk`, `findOne` with limit 1 and no count | The Local API, with `findOne` |
| `endpoints`, TanStack Start under a custom API route | The other `endpoints` tests, whose app uses the route `/custom-api` |
| `sdk`, dot segments are rejected without a request | None. It checks only the client. |

## Work, in this order

1. The server: HTTPS, limits, graceful stop, logging.
2. Query strings in Payload's nested form, such as `where[title][equals]=x`.
3. All collection, global and auth routes.
4. Custom endpoints on the app, collections and globals.
5. CORS, CSRF rules, cookies and error bodies.
6. Static panel files, and the hook-in point for panel data and GraphQL.

## Done when

- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `collections-rest` | 111 | 0 |
| `endpoints` | 14 | 0 |
| `sdk` | 63 | 0 |

## Watch out

- Payload's REST package is how ported websites talk to Cargohold, so the `sdk` suite counts as much as `collections-rest`.

## Read in Payload

- [`packages/payload/src/collections/endpoints`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/endpoints)
- [`packages/payload/src/globals/endpoints`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/globals/endpoints)
- [`packages/payload/src/auth/endpoints`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/auth/endpoints)
- [`packages/payload/src/utilities/handleEndpoints.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/utilities/handleEndpoints.ts)
- [`packages/sdk/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/sdk/src)
