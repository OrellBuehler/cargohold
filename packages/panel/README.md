# Admin panel

Payload's React panel as plain browser files. It gets all its data from the paths of [contract 6](../../docs/contracts.md#6-panel-data) and needs no JavaScript on the server.

```sh
bun install
bun run build    # dist
bun run check
bun run test
```

## Start page

The server answers every panel address with `dist/index.html`, in which it replaces `%ASSETS%` and `%BOOT%`. Contract 6 describes both. It serves the other files of `dist` below `<admin route>/_panel`. Their names contain a hash, and scripts and styles also exist compressed as `.br` and `.gz`. Fonts and the parts of the panel that a page does not need are files of their own.

## Components the server names

The server sends these as `@cargohold/panel#<name>`. A prop with a capital first letter and those marked with * are what the app itself defines for this place, as an element or a list of them. All props are optional unless they are printed in bold. The exact types are in [`src/server`](src/server).

| Name | Props |
| --- | --- |
| `AccountSettings` | **`languageOptions`** |
| `ActivityWidget` | `excludedCollections`, **`initialPages`** |
| `Children` | none. The place of the panel inside `providers` of the layout |
| `CollectionCards` | `globalData`: only the globals that are locked |
| `CollectionQueryWidget` | `collectionSlug`, `errors`, `items` with `id`, `label` and `value`, `title` |
| `CreateFirstUserView` | **`docPermissions`**, **`docPreferences`**, **`initialState`**, `loginWithUsername`, **`userSlug`** |
| `DefaultDashboard` | `beforeDashboard`*, `afterDashboard`*, **`layout`**, **`widgets`** |
| `DefaultNav` | `activeTab`, `beforeNav`*, `beforeNavLinks`*, `afterNavLinks`*, `afterNav`*, `CustomAvatar`, `CustomLogoutButton`, `navPreferences`, `settingsMenu`*, `settingsItemGroups`, `tabs` with `slug`, `label`, `icon`* and `content`*, where the tab of the collections is only `{"slug": "nav"}` |
| `DocumentHeader` | `AfterHeader`, `tabs`: elements for tabs of the app, otherwise `href`, `label`, `isActive`, `newTab`, `ariaLabel` and `Pill` |
| `ForgotPasswordView` | none |
| `LexicalDiffComponent` | none. An entry of `customDiffs` |
| `ListView` | see below |
| `LLMInstructionsCell` | **`text`**, `href` |
| `LoginView` | `Logo`, `beforeLogin`*, `afterLogin`*, and `prefillEmail`, `prefillUsername`, `prefillPassword` of `autoLogin` with `prefillOnly` |
| `LogoutView` | `inactivity`, `user` with `id` and `collection` |
| `ResetPassword` | **`token`** |
| `RscEntryLexicalCell` | none. An entry of `customCells` |
| `UnauthorizedView` | `withGutter`: inside of a document view |
| `UploadDropzoneWidget` | `excludedCollections` |
| `Verify` | `Logo`, `error`: the text when the address could not be verified |
| `VersionsView` | **`data`**, `limit`, `sort`, `currentlyPublishedVersion`, `latestDraftVersion`, `inDrawer` |
| `VersionView` | **`versionTo`** and `versionFrom` with depth 1 and all locales, **`selectedLocales`**, `currentlyPublishedVersion`, `latestDraftVersion`, `previousVersion`, `previousPublishedVersion`, `customDiffs` |
| `WelcomeWidget` | **`displayName`** |

- **Lists:** `ListView` stands for the list, the trash, a folder and the list in a drawer. It has the props of Payload's `DefaultListView` without the ones that the browser computes: `columnState`, `Table`, `groupedData`, `hasCreatePermission`, `listPreferences` and `newDocumentURL`. Instead it gets `baseFilter`, `data`, `preferences`, `query`, `isInDrawer`, the parts of a `Table` of contract 6, `Component` as a `$reference` if the app has its own list view, `hierarchy` with the props of `HydrateHierarchyProvider` for a folder, and for a grouped list `groups` with `value`, `data`, `customCells` and, for a relationship, its title as `heading`.
- **Versions** other than `versionTo` and `versionFrom` need only `id`, `updatedAt`, `publishedLocale`, `version._status` and `version.updatedAt`.
- **Differences between versions:** `customDiffs` has an entry for each field with its own `Diff` component, by schema path. It is one element, which the browser repeats, or an object with one element per path, `<path>:<locale>` for a localized field. A rich text field of Lexical has `LexicalDiffComponent`.
- **Components that Payload marks as server components** but that only pass data on have no entry here. The server names the component they wrap: `HierarchyButton`, `HierarchyField`, `HierarchySidebarTabServer` and `HierarchyTypeFieldServer` become `HierarchyButtonClient`, `HierarchyFieldClient`, `HierarchySidebarTab` and `HierarchyTypeField` of `@payloadcms/ui`, and `RscEntryLexicalField` becomes `RichTextField` of `@payloadcms/richtext-lexical/client`.

## An app's own components

```sh
bun build.ts --components components.json --styles custom.css --out dist
```

`components.json` maps the name that the server sends to a file and its export: `{"/components/Logo#Logo": "app/components/Logo.tsx#Logo"}`. The file is relative to `components.json`, or an import from a package such as `@acme/plugin/rsc#Banner`. Each component is loaded when a page needs it. Environment variables that start with `NEXT_PUBLIC_` are replaced by their values. `--development` leaves out the minifier and turns on React's warnings.

A component that is not in `components.json` leaves its place to Payload's standard one, and the browser's console names it: `The panel has no component /components/Logo#Logo`.

### Server components

Components without `'use client'` run on the server in Payload. Here they run in the browser, and anyone can read their code there, also without a login. So the build stops until the app has marked each of them as safe:

```json
{ "/components/Logo#Logo": { "component": "app/components/Logo.tsx#Logo", "browserSafe": true } }
```

Components of Payload's own packages need no mark, because their code is public.

The build names every file of the app, or of the component's own package, that such a component brings to the browser. It points out environment variables, imports that belong to the server, `overrideAccess` other than `false`, `payload.db`, `payload.secret` and similar, and server functions. For marked components it repeats this as a warning. It cannot see a secret that is written into the code as plain text, so look at the files before you mark them. `bun build.ts --components components.json --list` prints the same as JSON and builds nothing.

The build never downloads a package. It turns off Bun's automatic install, which would otherwise fetch missing packages without a lockfile. Install the packages of the app first.

These components get the props that Payload gives them on the server:

- `payload`, `req`, `initPageResult`, `user`, `i18n`, `locale`, `permissions`, `params`, `searchParams`, `clientConfig`, `collectionConfig`, `globalConfig`, `docID` and `server`. The configs are the ones for the browser.
- `data`, `siblingData`, `value` and `clientField` for the parts of a field, from the form as it is when the component is drawn.
- `payload.find` and the other methods of Payload's SDK call the REST API as the current user, so access rules always apply. `overrideAccess` has no effect.
- `req.server.redirect`, `notFound` and the functions of `next/navigation` work, and a component can be `async`. An `async` component inside another one does not work.
- `DefaultTemplate` and `MinimalTemplate` of `@payloadcms/ui/rsc` work, if the server sends `templateProps`.

The server does not send the `serverProps` of the app's config, because apps put things there that the browser must not see. A value that the component needs belongs in `clientProps`, or comes from a Rust function (`load_component_data` of the admin settings) if it depends on the request. Environment variables are missing, except for those that start with `NEXT_PUBLIC_`. Functions in files with `'use server'` fail with a message when they are called. Port them to endpoints.

## Payload's browser tests

`e2e.ts` runs them unchanged against a stand-in for Cargohold: `reference/` starts real Payload with a config of its `test` folder and answers in the form of contract 6. It needs the checkout and the services of the [compatibility harness](../../compat/README.md).

```sh
bun compat/run.ts services
bun packages/panel/e2e.ts                               # all suites
bun packages/panel/e2e.ts i18n admin/e2e/list-view:4    # the second suite in four parts at the same time
bun packages/panel/e2e.ts --grep "custom css" admin/e2e/general
packages/panel/reference.sh fields --port 3000          # only the server
```

With `--server cargohold` the same tests run against Cargohold on Postgres:

```sh
cargo build -p cargohold-testapps
bun packages/panel/e2e.ts --server cargohold --retries 0 embed i18n
```

This starts `target/debug/cargohold-testapp`, or the program that `CARGOHOLD_TESTAPP` names, with a panel built for the components of the test app. The program reads the panel from the folder in `CARGOHOLD_PANEL_DIR`. A small server in front of it answers the two addresses that exist only for tests: `/api/re-initialize` runs the original seed of the test app, later it puts the seeded rows and files back, and `/api/local-api` calls the Local API. Everything else goes to Cargohold unchanged. `CARGOHOLD_TESTAPP=… POSTGRES_URL=… PAYLOAD_DATABASE=postgres packages/panel/reference.sh embed` starts only the servers.

`compat/pass/browser/` lists the tests that pass on Cargohold, one file for each area:

```sh
bun packages/panel/e2e.ts --server cargohold --pass compat/pass/browser/panel-browser.txt                 # only the listed tests
bun packages/panel/e2e.ts --server cargohold --pass compat/pass/browser/panel-browser.txt --add versions  # all tests, and lists those that pass
```

`excluded.toml` names the tests that are left out, with a reason. An entry can count for one database or one server only.

Payload runs these tests on MongoDB, and so does the command with the stand-in unless `--database` says otherwise. The parts of `versions` share a folder for uploads and must not run at the same time in one checkout. Suites of the same test app, such as those of `fields`, share one too and run one after the other.
