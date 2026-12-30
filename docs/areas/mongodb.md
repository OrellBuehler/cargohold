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

## State

The driver:

- `vendor/mongodb` is the official driver 3.11.0 without C. HTTPS uses Graviola, encrypted fields are removed. `vendor/mongodb.patch` has every changed line, and CI compares the folder with the release plus that patch.
- The upstream driver still needs AWS-LC or OpenSSL. The change has to be offered there before Cargohold can be published on crates.io, because a crate there cannot depend on a folder.
- `cargo-deny` does not check a folder for known faults. Look at the [advisories of the driver](https://rustsec.org/packages/mongodb.html) before every release of Cargohold.
- Without C there is no login with AWS, Kerberos or a client key that has a password, and no compression with snappy or zstd. Compression with zlib works.

The storage:

- `mongodb("mongodb://..")` has the options of Payload's `mongooseAdapter`: `allow_additional_keys`, `allow_id_on_create`, `auto_pluralization`, `big_int_ids`, `bulk_operations_single_transaction`, `clear_instead_of_drop` (`useAlternativeDropDatabase`), `client_options` (`connectOptions`), `collation`, `ensure_indexes`, `fallback_sort`, `index_hints`, `join_aggregations`, `migration_dir`, `migrations`, `migrate_on_start`, `transactions` and `transaction_options`. `for_cosmos_db`, `for_document_db` and `for_firestore` are Payload's `compatibilityOptions`.
- Documents are stored as Mongoose writes them: the same types, the same order of fields, ObjectIDs, `__v`, and the same collections and indexes. `PAYLOAD_DATABASE=mongodb bun crates/storage-check/run.ts writes` makes the same random writes with Payload and with Cargohold in two databases, for the 127 test apps that Payload itself starts on MongoDB. Every answer, every stored document and every index is the same.
- `bun compat/run.ts random --database mongodb` and `writes` send random requests to Payload and Cargohold. Reads and writes of all apps, over REST and GraphQL, were gone through on 2026-12-26: what still differs in this area is listed below and in `compat/random.toml`.
- Payload's own operations work on our storage: `PAYLOAD_DATABASE=mongodb bun crates/storage-check/run.ts tests <suite>`. All of its suites pass, except for six tests that replace or look into Mongoose's models, connection or queries: four of `joins`, one each of `database` and `relationships`.
- Transactions need a replica set, and `replicaSet` in the URL, as in Payload. A transaction that lost against another one can be told by `is_write_conflict(&error)`.
- Payload's predefined migrations for MongoDB work: `localize-status`, `relationships-v2-v3`, `sizes-to-variants` and `versions-v1-v2`.
- `cms.db.execute(..)` runs a MongoDB command that is given as extended JSON, such as `{ "find": "posts", "filter": {} }`, inside the transaction of the request.
- The tests in `crates/db-mongodb/tests` need a replica set. `.github/scripts/mongodb.sh` starts one in Docker, `MONGODB_URL` points to it.
- On Cargohold alone, the passing tests are in `compat/pass/mongodb.txt`. When an area adds tests to its list, `bun compat/run.ts try <suite> --area mongodb --database mongodb --add` adds them here.

### What differs from Payload on purpose

Filters:

- A value that does not fit the type of the field matches nothing. Payload answers with a server error or searches for `null`. An invalid id matches nothing, `not_equals` with one matches every document, and it is left out of a list. A part of an id in `like` or `contains` matches nothing, Payload ignores the condition.
- Values are converted by the type of the field everywhere, also inside blocks. In collections with join fields Payload converts lists of numbers and checkboxes, and ids in `all`, only when it counts, so it answers without documents and with the right `totalDocs`.
- `in` and `not_in` work on `relationTo`, `exists` works on `id` and through relationships, and `not_equals`, `in` and `not_in` take `{ relationTo, value }`.
- Relationships to several collections use the language of the request when they are translated.
- 24 letters that look like an ObjectID are searched as text in `contains` on a text field.
- `not_like` leaves out a value that is no text, such as a date or a number. Payload finds only the documents that have it. `like` works with `false`, 0 and what is no number, Payload ignores the condition.
- Lists of dates work in `in`, `not_in` and `all`.
- A translated field two levels inside a translated group or tab is found. Payload looks for it in a wrong place.
- `near` without a distance or with an impossible place matches nothing. Counts with `near` are exact, and documents found with `near` have their join fields.
- `near`, `within` and `intersects` are an error on fields that are no points, as on Postgres.
- A path that ends with a dot or goes on behind an id, such as `category.` or `category.id.more`, is an error. Payload finds nothing or everything.
- A filter of a join field to several collections can go through a relationship, such as `category.name`. Payload finds nothing then.

Reading:

- Sorting by a translated field inside a group or an array uses the language of the request. The name of a block works too. Sorting by a field of a related document also works in versions and join fields.
- Join fields sort by all given fields and then by the id, Payload by the first field.
- A join field that is read in all languages has the documents of all languages. One inside a translated group has its documents, and one inside a group also when `select` leaves out another field.
- A join field to several collections finds documents by a relationship inside a translated group. Payload finds none.
- Documents in a join field to several collections have only `relationTo` and `value`, not also `_id` and the fields they are sorted by.
- `skip` moves the start of `find`.
- A limit that is negative, less than 1 or no number gives all documents, and a page that is negative or no number is page 1, as on Postgres. A page also counts in join fields over GraphQL and with `pagination: false`, Payload ignores it there.
- `select` takes every value except `false` as `true`, as on Postgres. It returns blocks inside of blocks, Payload leaves them out.

Writing:

- Every relationship is checked on its own. When a query for one fails, Payload calls all that it checks after it in the same transaction invalid. Its checks of two rich texts run at once, so valid links can be called invalid.
- An empty object in a block is kept. Mongoose leaves it out.
- A relationship to something that is no id is an error of that field. Payload fails with a server error for a number.
- The message about a value of the wrong type shows the value as JSON and names the field. Payload shows it as Node prints it, and its message about a list in place of an id names no field.
- Text in a JSON or rich text field that would be too large as a number, such as `1e999`, stays text. Payload stores `null`.
- A translated field without a value stays without one when a version is restored or a mutation over GraphQL changes the document. Payload stores it as an object without languages.
- A document without the id that it needs is refused, Payload stores it with the id `null`. A document whose id has a comma can be read, Payload takes the id for a list.
- Whether a value that has to be unique is taken is not asked for text that is no id. Payload finds any document then.
- A document with the id 0 has its id in every answer. Payload leaves it out.
- A field named `id` inside a group or a tab is stored. Payload loses it.
- Point fields always get their index. A row or block without its point is stored without one, because MongoDB cannot index a list in which some points are empty. Payload stores an empty point there and can fail with a server error.
- The collection `globals` gets no indexes. It has one document per global, and Payload creates indexes for one global that get in the way of another one.
- `update_many` with `returning` answers with the documents that were changed. In Payload they can be missing when the change makes them leave the filter.
- `update_global` creates the global when it does not exist yet.

Start and migrations:

- The app waits up to ten seconds for its indexes and goes on while they are being created. `ensure_indexes(true)` waits until they are there and does not start when one fails.
- `localize-status` keeps each published document online, like our version for Postgres. Payload makes it a draft when it has a newer draft or no versions.
- `relationships-v2-v3` only writes documents in which an id changes.
- `blocks-as-json` and `row-ids` are for SQL databases, `execute_script` too.

### Left out

- `collectionsSchemaOptions`, `afterCreateConnection`, `afterOpenConnection` and `mongoMemoryServer`: they belong to Mongoose. `client_options` changes the connection.
- `usePipelineInSortLookup`: sorting never needs a pipeline inside `$lookup`.

## Done when

- The `database` suite and the suites of the core stage pass on MongoDB.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `mongodb-schema-build-cache` | 7 | 0 |
| `compound-index-require-exists` | 19 | 0 |

## Watch out

- An index cannot be created while an open transaction has read the collection. Look outside the transaction first, as `sizes-to-variants` does.
- MongoDB stops when it has too many files open, and every collection and index is a file. `crates/storage-check/run.ts` tells the test server to close unused ones earlier.
- A test that ends inside a transaction blocks the next `drop` of its database for up to 60 seconds.

## Read in Payload

- [`packages/db-mongodb/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/db-mongodb/src)
