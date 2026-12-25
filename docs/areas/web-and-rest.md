# Web and REST

Serves Payload's REST API with the same paths, status codes, headers and bodies.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/http` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [2. Documents and queries](../contracts.md#2-documents-and-queries), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | The first release |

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
