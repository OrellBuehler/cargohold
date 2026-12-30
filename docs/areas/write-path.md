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
- Files of upload collections are checked and stored by [Files](files.md) in `crates/files`. Create, update and delete call it.
- **Payload's tests:** 385 of the 496 tests of this area's suites pass and are listed in `compat/pass/write-path.txt`. 111 cannot pass through the stand-in.
- **Payload's browser tests:** those of `fields`, `fields-relationship`, `validate` and `field-paths` that can pass on Postgres do, 359 in total. They are listed in `compat/pass/browser/panel-server.txt`, and `packages/panel/excluded.toml` names the others with a reason. The file for `authorship` does not start with real Payload either, because it uses test helpers that are gone. With those replaced, the same four of its eight tests pass with Payload and with Cargohold.
- The walk over the fields with field hooks, locales and rows is written by [Hooks and Local API](hooks-and-local-api.md) in `crates/hooks`. It calls `validate` in `crates/fields` for each field. The checks and the hash for users come from [Login and access](login-and-access.md) in `crates/auth`.

What a delete does differently from Payload:

- If old versions or scheduled jobs of a document cannot be deleted, the call fails and nothing is deleted. Payload logs the error and deletes the document.
- Locks, preferences and scheduled jobs are skipped as long as the config has no collection for them.

What a duplicate does differently from Payload:

- With `selectedLocales`, a named tab that is localized keeps its values. Payload loses them.
- `selectedLocales=en,de` in an address names two languages. Payload understands only a list there, such as `selectedLocales[0]=en`, and loses every translated value otherwise.
- The copy is made in the language of the request. If the document has a virtual field that reads a related document, Payload goes on in all languages halfway through, and loses the new value of a translated field.

What storing does differently from Payload:

- When a document without translations is written again in all languages, such as a duplicate or an update with `locale=all`, Payload stores an empty row for every language on SQL databases. A translated field without a value then reads `{"en": null}` with `locale=all`. Cargohold stores no empty rows and gives `{}`.

What moving documents does differently from Payload:

- A request without a target is refused with 400. Payload fails with 500.
- A document that moves before all others, where the first one still has a key of the old format such as `aA`, gets the key `a0`. Payload makes a key out of it that it then refuses to read.

What an update of many documents does differently from Payload:

- Documents are updated one after the other, in the order of `sort`. Payload runs them at the same time, so its hooks run in no fixed order.
- When a document makes Postgres refuse a statement, nothing is saved, and every document is reported as an error. Payload reports the others as saved.
- With `bulk_operations_single_transaction`, a document that fails undoes only itself. In Payload's update it also undoes the documents before it, although they are reported as saved.

What transactions do differently from Payload:

- An operation that fails inside another one does not end the transaction of the outer one. When a hook catches the error, the rest is saved, also what the inner operation had written until then. Payload undoes everything so far, goes on without a transaction and reports success.
- When a hook rolls back the transaction of the operation around it, that operation fails and saves nothing. Payload reports success.

What validation does differently from Payload:

- A date without a time zone, such as `12/31/2024`, is read as UTC. Payload uses the time zone of the server.
- JSON schemas are checked by `crates/fields/src/json_schema`, which gives the same answers as zod for the cases in `crates/fields/tests/schemas.json`. The formats `credit_card`, `iban` and `jwt` and schemas that are only given as an address are refused with 501 instead of being ignored.
- A related document that cannot be checked because a part of Cargohold is missing is answered with 501. Payload logs every error of that check and calls the value invalid.
- A `_status` other than `draft` and `published` is an error of that field. Payload does not check it and fails with 500 if nothing else is wrong.
- A `createdAt` or `deletedAt` that is no date is an error of that field, and so is such an `updatedAt` of a new document. Payload does not check them. It fails with 500 when it stores them, and calls them valid in the validate operation.
- An update takes any `updatedAt`, because it is replaced anyway. Payload refuses one that is no date in collections and globals that share one list of fields in the config, since it adds its own fields to that list and checks them for the next collection.
- A document whose collection has IDs of its own needs one that fits. Without one, the answer is 400 instead of 500. For a text as the ID of a collection with numbers, Payload stores a document with the ID `NaN`, which no request finds again. On MongoDB it takes `true` for 1 and `false` for 0.

### Tests that cannot pass as they are

They look at lists that hooks fill inside Payload's own process, replace a function while they run, or never reach the server. These Rust tests check the same in their place. All files are in `crates/ops-write/tests` unless a path says otherwise.

| Payload's test | Rust test |
| --- | --- |
| `validate`, all locales through the locale filter, explicit locales in order, three passes at once, isolated state | `each_language_is_checked_on_its_own` in `validate.rs`, `hooks_of_a_validation_cannot_write_or_change_the_request` in `crates/hooks/tests/validation.rs` |
| `validate`, validate access and update access as its fallback | `access_rules_choose_the_document` in `validate.rs` |
| `validate`, order of the hooks | `hooks_run_as_validation` in `validate.rs` |
| `validate`, defaults before required fields | `invalid_data_gives_errors_and_saves_nothing` in `validate.rs` |
| `validate`, no second run of `beforeChange` and `afterRead` on publish | `publishing_all_languages_checks_each_one` in `validate.rs` |
| `validate`, input schema of a collection and a global | Both tests in `input_schema.rs`. `bun compat/run.ts config validate` compares the schemas themselves with Payload's. |
| `sort`, a batch with a refused document stays unchanged | `a_refused_move_changes_no_document` in `reorder.rs` |
| `collections-rest`, bulk delete rollback | `a_refused_bulk_delete_is_rolled_back` in `delete.rs` |
| `fields`, date titles | None. They check a function of the admin panel, which is Payload's own code. |
| `fields`, limits of a calendar day | None here. The query for a date belongs to [Read path](read-path.md). |
| `fields`, equality of a list of relationships | None. They do nothing on SQL databases. |
| `fields`, hot module reload | None. There is no reload of a running server. |
| `fields`, label of a time zone field, `authorship`, which fields are added | None here. [App definition](app-definition.md) compares the finished configs with Payload's. |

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
