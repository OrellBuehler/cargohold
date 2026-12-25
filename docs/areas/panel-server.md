# Panel, server side

Answers the admin panel's requests with data, where Payload renders components on the server.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/panel` |
| Starts after | [Write path](write-path.md), [Read path](read-path.md), [Login and access](login-and-access.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations), [6. Panel data](../contracts.md#6-panel-data) |
| Needed by | [Rich text](rich-text.md), [Official plugins](official-plugins.md) |

## Work, in this order

1. The start data: client config, user, permissions, language and theme.
2. Form state, including conditions, validation and filter options.
3. Document view data: versions, locks, preview addresses and permissions.
4. List view data with columns, filters and preferences.
5. Dashboard, navigation and the rest of the 15 server functions.
6. The panel's files inside the compiled program.

## Done when

- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `form-state` | 56 | 56 |
| `dashboard` | 21 | 43 |

## Watch out

- The client config must not contain anything the user may not see.
- Name components by package and export. `RichTextField` exists in two packages.

## Read in Payload

- [`packages/ui/src/serverFunctions`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/ui/src/serverFunctions)
- [`packages/ui/src/utilities/buildFormState.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/ui/src/utilities/buildFormState.ts)
- [`packages/ui/src/layouts/Root/getRootLayoutData.ts`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/ui/src/layouts/Root/getRootLayoutData.ts)
- [`packages/ui/src/views/Document/index.tsx`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/ui/src/views/Document/index.tsx)
- [`packages/ui/src/views/List`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/ui/src/views/List)
