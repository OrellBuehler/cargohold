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

- **There:** `find`, `find_by_id`, `find_distinct` and `count` with access rules, hooks, sort, pages, trash, drafts, joins and lock status. `crates/query` checks every filter, sort and join against hidden fields, field access rules and the read rules of related collections, and has the helpers for `select`, drafts, version fields and paths that other areas use.
- **Missing:** nothing of its own. The tests below that do not pass yet wait for other areas: reading versions ([Versions and globals](versions-and-globals.md)), [GraphQL](graphql.md), writing uploads ([Files](files.md)) and the editor of [Rich text](rich-text.md).
- The walk over a found document (`select`, `depth`, `populate`, locales) is in `crates/hooks`. The documents of a page go through it side by side, so that their related documents are loaded together.

What a query does differently from Payload:

- Field access rules run only for the fields in the query, not for all fields of the collection. A rule that only looks at the request gives the same answer.
- In a path over several relationships, each step keeps to the documents the user may read. Payload applies the later rules to the wrong document.
- Virtual fields also work in access rules of related collections and in filters of joins.
- A path with more than 100 segments is rejected, so that a long one cannot exhaust the stack.
- `findDistinct` also works on a virtual field inside a group. Payload fails there.
- A filter also reaches a localized field inside another localized field. Payload rejects such a path.
- Sorting by a field inside an array, a block or a has-many relationship gives full pages. Payload on SQL returns fewer documents than the limit.
- When a `select` has both `true` and `false`, only the fields with `false` are left out, as in Payload on MongoDB. On SQL, Payload leaves out both.
- When two versions of a document were saved in the same millisecond, the one with the higher ID is the newest draft. Payload leaves the choice to the database.

`crates/query/tests/payload` holds about 1,200 filters, sort keys and joins with the answers of Payload's own checks, and a test compares Cargohold with them. To write the answers again after a change in `answers.ts` (needs the checkout that `bun compat/run.ts services` downloads):

```sh
bun crates/query/tests/payload/answers.ts > crates/query/tests/payload/answers.jsonl
```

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

These tests cannot run against Cargohold, because they change functions in JavaScript or never call the server:

| Test | Instead |
| --- | --- |
| `select`: should pass req + select context to the select function | `a_select_function_gets_the_operation_and_the_user` in `crates/ops-read/tests/read.rs` |
| `select`: the two tests with Postgres logs count the SQL statements of Payload's own adapter | Excluded, a read or simple write is one statement in Cargohold |
| `sort`: should leave a batch unchanged when proposed data is excluded | Belongs to the [write path](write-path.md) |
| `sort`: orderable join, should set order by default | Only looks at a document from an earlier test. The tests after it need the same order key |
| `localization`: ensure nested localized fields keep localized property | `crates/app` compares the finished config of this app with Payload's |
| `localization`: should keep the fallbackLocale of the request | Excluded, a function gets its own request and cannot change that of its caller |
| `localization`: should set other locales to draft upon creation | Runs only on MongoDB |
| `localization`: four tests of the `localizeStatus` migration | Belong to [Migrations](migrations.md) |

## Watch out

- A user must not learn a hidden value by filtering or sorting on it. Payload rejects such queries, so Cargohold does too.

## Read in Payload

- [`packages/payload/src/database/queryValidation`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/database/queryValidation)
- [`packages/payload/src/collections/operations/find.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/find.ts)
- [`packages/payload/src/collections/operations/findByID.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/findByID.ts)
- [`packages/payload/src/collections/operations/findDistinct.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/findDistinct.ts)
- [`packages/payload/src/fields/hooks/afterRead`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/fields/hooks/afterRead)
