# Read path

Turns queries into documents: filter, sort, page, select, populate and localize.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/query`<br>`crates/ops-read` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [2. Documents and queries](../contracts.md#2-documents-and-queries), [3. Storage](../contracts.md#3-storage), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | [Versions and globals](versions-and-globals.md), [GraphQL](graphql.md), [Panel, server side](panel-server.md), [Rich text](rich-text.md) |

## State

From the first slice:

- **There:** `find` with access rules, hooks, sort and pages. `crates/query` refuses a filter or sort on a hidden field, so that password hashes cannot be guessed through queries.
- **Missing:** find by ID, find one, count, distinct, joins, `select`, `populate`, drafts, trash, locales. Relationships are returned as IDs at every depth. A query on a field with a read rule is refused with 501.
- `compare` with real Payload shows no difference in the rows of `collections-rest`, only in relationships that Payload populates.

## Work, in this order

1. Parsing and checking of `where`, with all 16 operators and field access rules applied to the query itself.
2. `select`, `populate`, `depth` and `defaultPopulate`.
3. Sorting, paging, counts and distinct values.
4. Locales and fallback locales.
5. Virtual fields and values read through relationships.

## Done when

- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `select` | 121 | 0 |
| `sort` | 45 | 2 |
| `relationships` | 85 | 0 |
| `localization` | 195 | 53 |
| `localization-rtl` | 0 | 0 |

## Watch out

- A user must not learn a hidden value by filtering or sorting on it. Payload rejects such queries, so Cargohold does too.

## Read in Payload

- [`packages/payload/src/database/queryValidation`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/database/queryValidation)
- [`packages/payload/src/collections/operations/find.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/find.ts)
- [`packages/payload/src/collections/operations/findByID.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/findByID.ts)
- [`packages/payload/src/collections/operations/findDistinct.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/findDistinct.ts)
- [`packages/payload/src/fields/hooks/afterRead`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/fields/hooks/afterRead)
