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

From the first slice:

- **There:** create and bulk delete, with access rules, collection hooks and one transaction per call. `crates/fields` has default values, field access rules, groups and tabs, hidden fields and points. Creating a user hashes the password.
- **Missing:** validation, apart from email and password of a user. Field hooks, update, delete by ID, duplicate, drafts, locales, `select`, locks, uploads, users with a username, API key or email verification, and who created or changed a document.
- A write that needs something from this list is refused with 501, so that no wrong rows are stored. Validation is the exception: values are stored unchecked.
- If the database fails during a bulk delete, everything is rolled back and the call fails. Payload reports an error per document.
- `delete_by_id` is worth doing first. Most tests of `collections-rest` clean up with it.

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
