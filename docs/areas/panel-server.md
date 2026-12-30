# Panel, server side

Answers the admin panel's requests with data, where Payload renders components on the server.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/panel` |
| Starts after | [Write path](write-path.md), [Read path](read-path.md), [Login and access](login-and-access.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context), [5. Operations](../contracts.md#5-operations), [6. Panel data](../contracts.md#6-panel-data) |
| Needed by | [Rich text](rich-text.md), [Official plugins](official-plugins.md) |

## State

- **There:** the start data, form state with conditions, validation and filter options, the pages for documents, versions, lists, trash, folders with their tree in the sidebar, dashboard, account, login and the first user, all 15 server functions, and the features, blocks and views of [rich text](rich-text.md) editors. The preferences of Payload's own endpoints are in `crates/app`.
- **Browser tests:** `compat/pass/browser/panel-server.txt`, `rich-text.txt` and `files.txt` list the ones that pass. `bun packages/panel/e2e.ts --server cargohold --pass <file>` runs them.
- **Not checked yet:** the panel pages of the [official plugins](official-plugins.md).

What other areas and apps use:

| Item | Use |
| --- | --- |
| `AdminPanel::new(files)` | Implements `Panel` of the contracts |
| `PanelFiles::from_env()` | The panel's files: the folder that `CARGOHOLD_PANEL_DIR` names, or the files inside the program |
| `PanelFiles::from_dir(dir)`, `PanelFiles::embedded()` | One or the other |

### Files inside the program

`crates/panel/build.rs` puts a built panel into the program. It takes the folder that `CARGOHOLD_PANEL_DIR` names while Cargo runs, or `crates/panel/files/dist`, which releases contain. Without either the program needs the variable at run time. An app with React components of its own builds its panel and names the folder in `.cargo/config.toml`:

```sh
bun packages/panel/build.ts --components components.json --out panel
```

```toml
[env]
CARGOHOLD_PANEL_DIR = { value = "panel", relative = true }
```

During development the same variable at run time serves the folder directly, without a new build of the program.

### What differs from Payload

- The client config leaves out `importMap`, the root `auth` settings and `loggingLevels`, which the panel does not read. It never contains a function, only a mark where one is set.
- `serverProps` of a component stay on the server. The browser gets `clientProps`. Payload's own folder button and field for allowed types are the exception, their props are known.
- A server component of the app becomes a browser component. It gets the props that Payload's client components get. A row label also gets `rowLabel`, `rowNumber` and `blockType`.
- A component of the app that is not in the built panel leaves its place to the standard one everywhere. Payload does this for the navigation, the dashboard, descriptions, lists and a few more, and shows nothing in the other places: buttons, labels, fields and views of documents. A page of the app that replaces no standard one says "Nothing found".
- Form state shows a private error as "Something went wrong.", as the REST API does. Payload shows its text.
- `switch-language` accepts only letters, digits, `-` and `_`, because the value ends up in a cookie.
- The label of an option can be an `Element` where Payload takes JSX: `("ship", Element::new("svg"))`. Its HTML tags and props go to the browser as they are.
- The condition of a document tab is `true` or `false`. Payload calls a function.
- Lists do not repeat `depth` in the query they send back.
- Searching a list for a word skips number fields. Payload on Postgres then finds every document without a number, or fails if the ID is searched.

### Tests that cannot pass as they are

| Payload's test | Instead |
| --- | --- |
| `form-state`, 83 integration tests of `mergeServerFormState`, `reduceFieldsToValues` and other functions of the browser | The panel contains these functions unchanged, and the browser tests of `form-state` use them |
| `dashboard`, should ignore a default sort on a field the reader cannot access | It changes a rule in the running JavaScript. `pinned_documents_ignore_a_sort_the_user_may_not_use` in `crates/panel` |
| `dashboard`, should reject unauthenticated preference writes | `preferences_belong_to_a_user` in `crates/panel` |
| `dashboard`, the three about widget types | None. They check generated TypeScript types and never call the server |

Browser tests that cannot pass are in `packages/panel/excluded.toml`, each with its reason. Most of them expect IDs that are text and fail with real Payload on Postgres too.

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
