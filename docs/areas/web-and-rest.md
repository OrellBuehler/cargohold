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

- **There:** the server, the router with own and built-in endpoints, all routes of collections and globals, query strings as in `qs`, route patterns as in `path-to-regexp`, JSON and multipart bodies with their limits and temporary files, a long query sent as a POST, language and locale of a request, CORS, error bodies with `afterError` hooks.
- **Missing:** files that the browser sent straight to a storage provider (the `file` field with JSON in it, for [Files](files.md)), HTTPS, configurable limits, logging, panel files, the Open Graph image. The limit for JSON bodies is fixed at 64 MiB.
- The login routes and `GET /access` are written in [Login and access](login-and-access.md). They reach the router through `endpoints` of the collection and the app.
- A route whose operation is missing answers 501. `compat/pass/web-and-rest.txt` lists what passes.

### Different from Payload

- A query sent as a JSON body can choose `fallbackLocale`. Payload puts the value of `depth` in its place.
- A route parameter that is not valid percent-encoding is passed on as it is. Payload answers 500.
- In a route pattern, `(.*)` is the only custom pattern.
- Of the upload options, `limitHandler`, `debug`, `defCharset` and `defParamCharset` have no effect, `safeFileNames` takes no pattern of its own, and `parseNested` leaves names such as `photos[0]` as they are. `i64::MAX` as `request_size_limit` stands for no limit, `null` for any of the others.
- A file in `req.file` has no `md5`, `encoding`, `truncated` or `mv`.
- Without `localization`, a `locale` in the query is not kept on the request.

### Compared with Payload

`crates/http/tests/multipart.json` holds what Payload's own reader makes of 72 forms. `bun multipart.ts` in that folder writes it again from the checkout in `compat/.payload`.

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
