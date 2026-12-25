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

From the first slice:

- **There:** `crates/hooks` runs lists of hooks and the operation hooks. `crates/local-api` has every method of the Local API with Payload's messages for an unknown collection. Create, find and delete are behind it.
- **Missing:** field hooks. A write to a collection with a field hook is refused. Global hooks run nowhere yet. The other methods answer "not implemented" until the write and read path have them.
- A transaction whose local call is cancelled half way stays open until the connection is dropped.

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
