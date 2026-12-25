# GraphQL

Serves Payload's GraphQL API with the same schema.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/graphql` |
| Starts after | [Read path](read-path.md) |
| Contracts | [2. Documents and queries](../contracts.md#2-documents-and-queries), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | The first release |

## Work, in this order

1. The schema from the finished config, equal to Payload's as text.
2. An executor on a parser crate. The usual crate, `async-graphql`, needs a C toolchain.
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
