# GraphQL

Serves Payload's GraphQL API with the same schema.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/graphql` |
| Starts after | [Read path](read-path.md) |
| Contracts | [2. Documents and queries](../contracts.md#2-documents-and-queries), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | The first release |

## State

- **There:** the schema, a parser, the checks and an executor in `crates/graphql`, with every query and mutation that Payload generates and the custom ones of an app. `endpoints` returns the routes for `/api/graphql` and the playground, and `start` adds them. The schema is built at the first request, as in Payload. `print_schema` returns it as text, for `generate:graphQLSchema`.
- **Payload's tests:** `compat/pass/graphql.txt` lists what passes and which tests can't reach Cargohold.
- **Schema:** `bun compat/run.ts config` compares the schema of each of Payload's 141 test apps as text, or the error where Payload can't build one. Three apps are left out, with the reason in `compat/src/config.ts`.
- **Checks and answers:** `crates/graphql/tests/payload` holds about 640 queries with the answers of `graphql-js`, including texts and positions of errors, and a test compares Cargohold with them. To write the answers again (needs the checkout that `bun compat/run.ts services` downloads), or to compare 20,000 random queries made with seed 1:

```sh
bun crates/graphql/tests/payload/answers.ts > crates/graphql/tests/payload/answers.jsonl
bun crates/graphql/tests/payload/answers.ts 20000 1 > /tmp/random.jsonl
GRAPHQL_ANSWERS=/tmp/random.jsonl cargo test -p cargohold-graphql --lib
```

The parser is our own too. None of the parser crates gives the error texts of `graphql-js`, and it saves a dependency.

Limits that Payload does not have, against queries that would take the server down:

- A document can be nested 200 levels deep, counted through its fragments.
- Introspection can follow `fields`, `inputFields`, `interfaces` and `possibleTypes` two levels deep. Newer versions of `graphql-js` have the same rule.
- The check for fields that conflict stops after a million comparisons and refuses the query.
- A fragment that contains itself is refused. In Payload the request fails with an internal error.

Different from Payload, on purpose:

- Each query or mutation of a document has its own locale and draft setting. In Payload, those of one leak into the next.
- `Access` and `docAccess…` answer `permission: true` for what is allowed, and `canAccessAdmin: false` for everyone who can't. Payload answers with errors there, because its permissions have a shorter form than its schema. `docAccess…` of globals always fails in Payload.
- When a field that must not be null fails, the other fields of the document still finish before the answer is sent.
- Related documents come in the order of the field. Payload may answer them in the order in which they were loaded.
- A related document that can't be loaded, for example because a rule filters by a hidden field, is `null` alone. In Payload, all related documents that are loaded at the same time are `null` too.
- With `select: true`, a related folder or tag is there when the query asks for its path (`_h_slugPath` or `_h_titlePath`), and so is any related document when the query asks for a virtual field that reads another document. In Payload it is `null`, because the selection changes while the document is loaded.
- A document with type definitions gets one error, that it can't be executed. Payload also checks the types in it.
- `GET /api/graphql` answers 404. Payload answers 405.
- The playground loads its scripts in a fixed version, with a hash that the browser checks.
- Introspection counts as "in production" unless `NODE_ENV` is `development` or `test`.

As in Payload, easy to miss:

- What is denied is `null` in `Access`, not `permission: false`.
- `null` is not the same as leaving an argument out. `pagination: null` gives all documents, but with a `limit` it still counts the pages, except on MongoDB. `limit: null` on a join field gives all documents and says `hasNextPage: true`.
- A join field can only be sorted by one field. With a comma in `sort`, the newest documents come first.
- `maxComplexity` counts fields, not documents. A join or a list with a high limit costs the same as one with a low limit.

## Work, in this order

1. The schema from the finished config, equal to Payload's as text.
2. A parser and an executor. The usual crate, `async-graphql`, needs a C toolchain.
3. Queries and mutations for collections, globals and auth.
4. Limits on query complexity.
5. Custom queries and mutations in Rust.

## Done when

- The generated `schema.graphql` equals Payload's for every ported test app.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `graphql` | 16 | 0 |
| `collections-graphql` | 50 | 0 |
| `custom-graphql` | 3 | 0 |
| `graphql-schema-gen` | 0 | 0 |

## Watch out

- Reads go through the batch loader in the Local API. Otherwise lists cause one query per row.

## Read in Payload

- [`packages/graphql/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/graphql/src)
