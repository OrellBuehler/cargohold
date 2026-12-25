# Compatibility

Real Payload is the reference, at commit `c3bb921` (4.0.0-beta.15). The first five checks prove Cargohold itself. The last two prove each ported app.

| Check | How it works |
| --- | --- |
| Same derived files | The port tool converts Payload's test configs to Rust. The finished config, SQL tables, GraphQL schema and generated types must equal Payload's |
| Side by side | Send the same requests to both, each with its own database. Compare status, headers, body and the stored rows. IDs, times and tokens are normalised |
| Payload's own tests | The tests stay in TypeScript. A test-only package stands in for `payload` and sends each call to Cargohold |
| Back and forth | Payload writes, Cargohold changes, Payload reads again, on one database. Old passwords and tokens must work in both |
| Speed limits | Start time, memory and rebuild time are measured in CI and may not get worse |
| Recorded examples | Every translated function must give the same result as the original for the recorded inputs |
| Ported app against original | Both run on copies of the same database and answer the same requests, once for each user role |

Payload's MIT licence allows reuse of its code and tests if its copyright notice stays with them. The harness downloads Payload instead of copying it.

## Where the parts live

| Path | Content | Owner |
| --- | --- | --- |
| `compat/` | Harness, stand-in package, runners | [Test harness and CI](areas/test-harness.md) |
| `crates/testapps`, one folder for each suite | The suite's config, ported to Rust | The area that owns the suite |
| `compat/pass/<area>.txt` | The tests this area passes. `<area>` is the file name of the area's page | That area |

## Checks on every pull request

- Formatting, Clippy with warnings as errors, and our own tests.
- `unsafe` forbidden in all our crates by a workspace setting.
- A build with the C compiler switched off (`CC=/bin/false CXX=/bin/false`).
- `cargo-deny`: blocks crates that build C, unknown sources, unsuitable licences and known vulnerabilities.
- The list of dependencies that contain `unsafe` may not grow without review.
- The pass lists of all areas. A test that passed once may not fail again.
- JavaScript packages, used only for the panel and the tests: a fixed version of Bun, a frozen lockfile, install scripts off, and new releases held back for 7 days.
- `bun audit` for known vulnerabilities.
- GitHub Actions pinned to exact commits.

Every night, random-input tests run against the query parser, uploads and rich text, and the full suites run on all databases.

## Which suite belongs to which area

99 folders in Payload's `test/` belong to an area. Together they hold about 4,300 integration tests and 2,100 browser tests. The numbers come from counting in the source, so tests made in loops count once.

An area owns both kinds. Its browser tests can only run once both panel areas are far enough.

| Suite | Area | Integration tests | Browser tests |
| --- | --- | ---: | ---: |
| `a11y` | [Panel, browser side](areas/panel-browser.md) | 0 | 60 |
| `access-control` | [Login and access](areas/login-and-access.md) | 129 | 102 |
| `admin` | [Panel, browser side](areas/panel-browser.md) | 0 | 295 |
| `admin-bar` | [Panel, browser side](areas/panel-browser.md) | 0 | 1 |
| `admin-root` | [Panel, browser side](areas/panel-browser.md) | 2 | 13 |
| `admin-routing` | [Panel, browser side](areas/panel-browser.md) | 7 | 8 |
| `array-update` | [Write path](areas/write-path.md) | 5 | 0 |
| `auth` | [Login and access](areas/login-and-access.md) | 152 | 16 |
| `auth-api-key` | [Login and access](areas/login-and-access.md) | 11 | 9 |
| `auth-basic` | [Login and access](areas/login-and-access.md) | 0 | 2 |
| `auth-session` | [Login and access](areas/login-and-access.md) | 0 | 6 |
| `authorship` | [Write path](areas/write-path.md) | 37 | 8 |
| `base-access` | [Login and access](areas/login-and-access.md) | 7 | 0 |
| `base-path` | [Panel, browser side](areas/panel-browser.md) | 0 | 4 |
| `bulk-edit` | [Panel, browser side](areas/panel-browser.md) | 0 | 26 |
| `cli` | [App definition](areas/app-definition.md) | 78 | 0 |
| `collections-graphql` | [GraphQL](areas/graphql.md) | 50 | 0 |
| `collections-rest` | [Web and REST](areas/web-and-rest.md) | 111 | 0 |
| `compound-index-require-exists` | [Postgres](areas/postgres.md) | 19 | 0 |
| `config` | [App definition](areas/app-definition.md) | 15 | 0 |
| `custom-graphql` | [GraphQL](areas/graphql.md) | 3 | 0 |
| `dashboard` | [Panel, server side](areas/panel-server.md) | 21 | 43 |
| `database` | [Postgres](areas/postgres.md) | 356 | 0 |
| `dataloader` | [Hooks and Local API](areas/hooks-and-local-api.md) | 4 | 0 |
| `drizzle-kit-runtime` | [Migrations](areas/migrations.md) | 0 | 0 |
| `email` | [Jobs and services](areas/jobs-and-services.md) | 0 | 0 |
| `email-nodemailer` | [Jobs and services](areas/jobs-and-services.md) | 2 | 0 |
| `email-resend` | [Jobs and services](areas/jobs-and-services.md) | 0 | 0 |
| `embed` | [Panel, browser side](areas/panel-browser.md) | 0 | 2 |
| `endpoints` | [Web and REST](areas/web-and-rest.md) | 14 | 0 |
| `field-access-context` | [Hooks and Local API](areas/hooks-and-local-api.md) | 18 | 0 |
| `field-error-states` | [Panel, browser side](areas/panel-browser.md) | 0 | 13 |
| `field-paths` | [Write path](areas/write-path.md) | 2 | 2 |
| `field-perf` | [Panel, browser side](areas/panel-browser.md) | 0 | 0 |
| `fields` | [Write path](areas/write-path.md) | 261 | 354 |
| `fields-relationship` | [Write path](areas/write-path.md) | 4 | 40 |
| `file-versioning` | [Files](areas/files.md) | 100 | 0 |
| `folders` | [Versions and globals](areas/versions-and-globals.md) | 6 | 3 |
| `form-state` | [Panel, server side](areas/panel-server.md) | 56 | 56 |
| `globals` | [Versions and globals](areas/versions-and-globals.md) | 13 | 0 |
| `graphql` | [GraphQL](areas/graphql.md) | 16 | 0 |
| `graphql-schema-gen` | [GraphQL](areas/graphql.md) | 0 | 0 |
| `group-by` | [Panel, browser side](areas/panel-browser.md) | 0 | 45 |
| `hierarchy` | [Versions and globals](areas/versions-and-globals.md) | 52 | 61 |
| `hooks` | [Hooks and Local API](areas/hooks-and-local-api.md) | 50 | 6 |
| `i18n` | [Panel, browser side](areas/panel-browser.md) | 0 | 8 |
| `image-size-options` | [Files](areas/files.md) | 0 | 0 |
| `joins` | [Postgres](areas/postgres.md) | 178 | 36 |
| `joins-polymorphic-memberships` | [Postgres](areas/postgres.md) | 13 | 0 |
| `kv` | [Jobs and services](areas/jobs-and-services.md) | 4 | 0 |
| `lexical` | [Rich text](areas/rich-text.md) | 98 | 144 |
| `lexical-mdx` | [Rich text](areas/rich-text.md) | 5 | 0 |
| `live-preview` | [Rich text](areas/rich-text.md) | 20 | 39 |
| `llm-instructions` | [Official plugins](areas/official-plugins.md) | 40 | 2 |
| `localization` | [Read path](areas/read-path.md) | 195 | 53 |
| `localization-rtl` | [Read path](areas/read-path.md) | 0 | 0 |
| `locked-documents` | [Versions and globals](areas/versions-and-globals.md) | 20 | 49 |
| `login-with-username` | [Login and access](areas/login-and-access.md) | 4 | 0 |
| `migrations-cli` | [Migrations](areas/migrations.md) | 0 | 0 |
| `mongodb-schema-build-cache` | [MongoDB](areas/mongodb.md) | 7 | 0 |
| `nested-fields` | [Write path](areas/write-path.md) | 0 | 0 |
| `plugin-cloud-storage` | [Files](areas/files.md) | 99 | 3 |
| `plugin-ecommerce` | [Official plugins](areas/official-plugins.md) | 35 | 9 |
| `plugin-form-builder` | [Official plugins](areas/official-plugins.md) | 57 | 18 |
| `plugin-import-export` | [Official plugins](areas/official-plugins.md) | 273 | 51 |
| `plugin-mcp` | [Official plugins](areas/official-plugins.md) | 165 | 1 |
| `plugin-multi-tenant` | [Official plugins](areas/official-plugins.md) | 28 | 49 |
| `plugin-nested-docs` | [Official plugins](areas/official-plugins.md) | 20 | 5 |
| `plugin-redirects` | [Official plugins](areas/official-plugins.md) | 3 | 3 |
| `plugin-search` | [Official plugins](areas/official-plugins.md) | 23 | 0 |
| `plugin-sentry` | [Official plugins](areas/official-plugins.md) | 0 | 0 |
| `plugin-seo` | [Official plugins](areas/official-plugins.md) | 22 | 9 |
| `plugin-stripe` | [Official plugins](areas/official-plugins.md) | 7 | 0 |
| `plugins` | [App definition](areas/app-definition.md) | 6 | 0 |
| `query-presets` | [Jobs and services](areas/jobs-and-services.md) | 14 | 26 |
| `queues` | [Jobs and services](areas/jobs-and-services.md) | 111 | 4 |
| `relationships` | [Read path](areas/read-path.md) | 85 | 0 |
| `sdk` | [Web and REST](areas/web-and-rest.md) | 63 | 0 |
| `select` | [Read path](areas/read-path.md) | 121 | 0 |
| `server-url` | [Panel, browser side](areas/panel-browser.md) | 0 | 2 |
| `sizes-to-variants` | [Files](areas/files.md) | 23 | 0 |
| `sort` | [Read path](areas/read-path.md) | 45 | 2 |
| `storage-azure` | [Files](areas/files.md) | 41 | 4 |
| `storage-gcs` | [Files](areas/files.md) | 18 | 0 |
| `storage-r2` | [Files](areas/files.md) | 24 | 4 |
| `storage-s3` | [Files](areas/files.md) | 109 | 26 |
| `storage-vercel-blob` | [Files](areas/files.md) | 35 | 5 |
| `tags` | [Versions and globals](areas/versions-and-globals.md) | 9 | 4 |
| `trailing-slash` | [Panel, browser side](areas/panel-browser.md) | 0 | 6 |
| `trash` | [Versions and globals](areas/versions-and-globals.md) | 103 | 43 |
| `types` | [App definition](areas/app-definition.md) | 2 | 0 |
| `untyped` | [App definition](areas/app-definition.md) | 0 | 0 |
| `upload-dynamic` | [Files](areas/files.md) | 49 | 0 |
| `upload-transformers` | [Files](areas/files.md) | 99 | 2 |
| `uploads` | [Files](areas/files.md) | 134 | 142 |
| `uuid-v7` | [Postgres](areas/postgres.md) | 6 | 0 |
| `v4` | [Panel, browser side](areas/panel-browser.md) | 0 | 4 |
| `validate` | [Write path](areas/write-path.md) | 121 | 3 |
| `versions` | [Versions and globals](areas/versions-and-globals.md) | 173 | 148 |

### Suites that do not count

| Suite | Reason |
| --- | --- |
| `__helpers` | Shared helpers |
| `__setup` | Shared setup |
| `_community` | Sandbox for bug reports |
| `app` | Host app, no tests |
| `app-tanstack` | Host app, no tests |
| `benchmark-blocks` | No tests |
| `create-payload-app` | Payload's own project generator |
| `evals` | No tests |
| `hmr` | Reloading JavaScript while running. `cargohold dev` rebuilds instead |
| `import-test` | No tests |
| `loader` | Loading of JavaScript modules in Node |
| `localstack-init` | Setup files |
| `payload-cloud` | Payload's own hosting service |
| `scripts` | Setup files |
