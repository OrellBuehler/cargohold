# MongoDB

Stores documents in MongoDB in the same shape as Payload.

| | |
| --- | --- |
| Stage | 4 |
| Owns | `crates/db-mongodb` |
| Starts after | [Postgres](postgres.md) |
| Contracts | [2. Documents and queries](../contracts.md#2-documents-and-queries), [3. Storage](../contracts.md#3-storage) |
| Needed by | [Speed and first release](speed-and-release.md) |

## Work, in this order

1. Get the official driver to build without C. Version 3.11 needs one of two TLS features, and both bring in C. Offer the change upstream and keep a fork until it is released.
2. Collections, indexes and stored values as Mongoose writes them, including ObjectIDs and version keys.
3. Queries, joins and sorting as aggregations.
4. Transactions on replica sets.

## Done when

- The `database` suite and the suites of the core stage pass on MongoDB.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `mongodb-schema-build-cache` | 7 | 0 |

## Watch out

- The driver change can start at any time, because it depends on others.

## Read in Payload

- [`packages/db-mongodb/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/db-mongodb/src)
