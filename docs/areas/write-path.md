# Write path

Validates, transforms and stores documents on create, update, duplicate and delete.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/fields`<br>`crates/ops-write` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [2. Documents and queries](../contracts.md#2-documents-and-queries), [3. Storage](../contracts.md#3-storage), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | [Versions and globals](versions-and-globals.md), [Files](files.md), [Jobs and services](jobs-and-services.md), [Panel, server side](panel-server.md), [Rich text](rich-text.md) |

## State

- **There:** create, update, duplicate, delete and validate, for one document by ID and update and delete for many by query, with access rules, collection hooks, validation, a check of every language when all are published at once, one transaction per call, versions, drafts, a publish status per language and document locks. A new password of a user is hashed. `crates/fields` has the validation of every field type, the fields that record who created and changed a document, generated slugs, the keys of orderable collections, and the merging of languages. `crates/ops-write` has the endpoint that moves documents in an orderable collection.
- **Missing:** uploads. A write to a collection with uploads is refused with 501. `requireExists` of a unique index over several fields is not read yet, because only MongoDB uses it.
- The walk over the fields with field hooks, locales and rows is written by [Hooks and Local API](hooks-and-local-api.md) in `crates/hooks`. It calls `validate` in `crates/fields` for each field. The checks and the hash for users come from [Login and access](login-and-access.md) in `crates/auth`.

What a delete does differently from Payload:

- If old versions or scheduled jobs of a document cannot be deleted, the call fails and nothing is deleted. Payload logs the error and deletes the document.
- Locks, preferences and scheduled jobs are skipped as long as the config has no collection for them.

What a duplicate does differently from Payload:

- With `selectedLocales`, a named tab that is localized keeps its values. Payload loses them.

What moving documents does differently from Payload:

- A request without a target is refused with 400. Payload fails with 500.

What an update of many documents does differently from Payload:

- Documents are updated one after the other, in the order of `sort`. Payload runs them at the same time, so its hooks run in no fixed order.

What validation does differently from Payload:

- A date without a time zone, such as `12/31/2024`, is read as UTC. Payload uses the time zone of the server.
- JSON schemas support the keywords that Payload's tests and types use. `pattern`, `patternProperties`, `format` and schemas that are only given as an address are refused with 501 instead of being ignored.
- A related document that cannot be checked because a part of Cargohold is missing is answered with 501. Payload logs every error of that check and calls the value invalid.

## Work, in this order

1. Validation for all field types, with Payload's messages and error paths.
2. Default values, conditions, filter options and localized values on write.
3. Array and block rows with stable IDs.
4. Create, update by ID and by query, duplicate, delete, and the separate validate operation.
5. Authorship fields and orderable collections.

## Done when

- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `fields` | 261 | 354 |
| `nested-fields` | 0 | 0 |
| `field-paths` | 2 | 2 |
| `fields-relationship` | 4 | 40 |
| `validate` | 121 | 3 |
| `array-update` | 5 | 0 |
| `authorship` | 37 | 8 |

## Watch out

- Validation messages exist in many languages. Take them from Payload's translations package, with its licence notice.

## Read in Payload

- [`packages/payload/src/fields`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/fields)
- [`packages/payload/src/collections/operations/create.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/create.ts)
- [`packages/payload/src/collections/operations/utilities/update.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/utilities/update.ts)
- [`packages/payload/src/duplicateDocument`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/duplicateDocument)
