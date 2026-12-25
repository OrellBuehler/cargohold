# Hooks and Local API

Runs app code at the right moments, and lets app code call every operation.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/hooks`<br>`crates/local-api` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations) |
| Needed by | The first release |

## State

- **There:** `crates/hooks` runs lists of hooks, the operation hooks and all five steps for fields (`beforeValidate`, `beforeChange`, `afterChange`, `afterRead`, `beforeDuplicate`) with access rules, defaults, validation, locales, `select` and `depth`. Its loader fetches related documents of one request together. It also has the shared part of the validate operation: one run per language, each with its own request. `crates/local-api` has every method of the Local API with Payload's messages for an unknown collection, including `find_one`, `find_unique` and `auth`.
- **Missing:** methods of the Local API answer "not implemented" until their area has them.
- **Payload's tests:** `compat/pass/hooks-and-local-api.txt` lists what passes and which tests can't reach Cargohold, with the Rust test that covers them. Not listed yet, because they wait for another area:
  - GraphQL: two tests of `dataloader`, one of `field-access-context`.
  - Rich text: "should avoid infinite loops" of `dataloader`.
  - Versions and globals: the names of the four version operations in `beforeOperation`.
  - App definition: the four "hook parameter data" tests, which compare the finished config.
- A transaction whose local call is cancelled half way stays open until the connection is dropped.

Different from Payload, on purpose:

- The loader never gives a document that it fetched for one user to another user of the same request.
- Related documents are filled in after all field hooks of the document. Payload starts earlier, so there a slow hook may or may not see them.
- A rich text field without an editor is stored as it is. Payload refuses to start.

As in Payload, easy to miss:

- The value that an `afterChange` hook returns is lost for fields directly in a row, collapsible, array row, block, or a group or tab without a name. In a named group it stays. In `afterChange`, `set` changes the document that is answered, like a change to `originalDoc` in Payload, and `set_sibling` does nothing.
- With several `beforeDuplicate` hooks on a field, only the last result counts, and each gets the original value.

## Work, in this order

1. The full hook order for collections, globals and fields, with changed arguments passed on.
2. The request context that all hooks of one request share, including calls they make themselves.
3. The Local API for collections, globals, auth and jobs, in the request's transaction.
4. Loading of related documents in batches, so that hooks and `depth` do not cause one query per document.
5. Field access rules inside `afterRead` and `beforeChange`.

## Done when

- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `hooks` | 50 | 6 |
| `field-access-context` | 18 | 0 |
| `dataloader` | 4 | 0 |

## Watch out

- The Local API of Payload 4 respects access rules by default. `override_access` must be set on purpose.
- A hook may change its arguments, and later hooks see the change. The `hooks` suite covers this.

## Read in Payload

- [`packages/payload/src/collections/operations/utilities`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/utilities)
- [`packages/payload/src/fields/hooks`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/fields/hooks)
- [`packages/payload/src/collections/operations/local`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/operations/local)
- [`packages/payload/src/globals/operations/local`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/globals/operations/local)
- [`packages/payload/src/collections/dataloader.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/collections/dataloader.ts)
