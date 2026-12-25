# cargohold-contracts

The types and traits that all other crates share. [docs/contracts.md](../../docs/contracts.md) says what each contract covers, this page says how the code is put together.

## Where things are

| Contract | Modules |
| --- | --- |
| 1. App definition | `config`, `collection`, `global`, `field`, `hooks`, `endpoint`, `auth`, `upload`, `versions`, `jobs`, `commands`, `services`, `component`, `i18n`, and `sanitized` for the finished config |
| 2. Documents and queries | `value`, `query` |
| 3. Storage | `db`, and `memory` as the stub |
| 4. Request context | `request`, `cms`, `body` |
| 5. Operations | `operations`, `error`, `permissions`, `access` |
| 6. Panel data | `panel` |
| 7. Server under test | `crates/testapps` |

Everything is available at the root, except storage. `Find` is the operation, `db::Find` is the storage call.

## How it works

- **Builders.** `Collection::new("posts").field(text("title").required())`. Every option of Payload is a public field with a method of the same name in Rust spelling. A few names differ because Rust reserves the word or because the short form reads better: `where` is `filter`, `type` is `kind`, `dbName` is `db_name`, `graphQL` is `graphql`.
- **Unset, off and on.** `Toggle<T>` stands for `undefined`, `false` and `true` or an object. `.versions(true)`, `.versions(false)` and `.versions(CollectionVersions::new().max_per_doc(5))` all work.
- **App functions.** Each takes one struct with all its arguments and owns it. It may be a plain function, an `async fn` or a closure, and it may return the value or a `Result`. `outputs!` in each module lists what may be returned, so an access rule can return `bool`, `Where` or `Access`. An error of any type becomes a hidden error with status 500, and `Error` keeps its status and message.
- **Hooks return what changes.** `None` or `()` keeps the value. A field hook that changes its siblings returns a `FieldHookOutput` with `set_sibling`, because documents are not shared mutable objects as in JavaScript.
- **Documents.** `Document` is a JSON object that keeps the order of its keys. A missing key is `undefined`, `Value::Null` is `null`. `js_number`, `js_date_string` and `to_json` write numbers and dates as JavaScript does.
- **Fields are shared.** `Field` is a cheap handle. Changing one copies it first, so the same field can be used in several collections. `field.kind` holds the options of its type.
- **Requests.** `Req` is a cheap handle too. `req.with(|parts| ...)` makes a changed request. The context, the response headers and the data loader stay shared. `cms.request(options)` builds the request of a Local API call. Locale and user of a nested call never leak into the outer request, which they do in Payload.
- **Transactions.** `req.transaction(|req| async move { ... })` starts a transaction, or joins the one of the request. Only the call that started it commits or rolls back. If that call is dropped half way, the adapter's `abandon_transaction` runs. `req.after_transaction(|outcome| async move { ... })` runs work once the transaction has ended, such as deleting a file that no document names any more. Without a transaction it runs at the end of `req.without_transaction(...)`. To end a transaction by hand, use `cms.commit_transaction` and `cms.rollback_transaction`, not those of `cms.db`, so that this work runs too.
- **Operations.** `cms.operations` holds one trait object for each area. A trait method without an implementation answers "not implemented" with status 501, so an area can add its methods one by one.
- **Jobs.** `tasks.run`, `tasks.inline` and `tasks.job()` stand in for Payload's `tasks`, `inlineTask` and the job that changes while a workflow runs. A failed `Error::job_cancelled(...)` cancels the job for good. Schedule hooks get the default hook in their arguments, as in Payload.
- **Commands.** `config.command("import", Command::new("Import the old posts").required("file", json!({ "type": "string" })).handler(import))` adds a command to the app's command line, with a JSON schema for each input. `config.without_command("info")` takes one away. `args.cms().await` connects to the database, only when the command needs it.
- **Rich text schemas.** An editor's `json_schema` describes its values for `payload-types.ts`. It gets `JsonSchemas`, which knows the config, names shared types and turns the fields of a block into a schema.
- **JSON.** Every type serializes to Payload's names. In the finished config a function is `{"$function": true}`, an adapter `{"$adapter": "name"}`. Secrets are left out. A `Config` can be read back from such JSON. Its functions and adapters are placeholders that answer "not implemented".

## The memory database

`Memory` is a `DatabaseAdapter` and a `KvAdapter`. It stores documents, globals and versions, and it can filter, sort and page. It has no transactions, joins, unique indexes, geometry operators or filters across relationships.

## Left out on purpose

- `telemetry`: Cargohold sends none.
- `logger`: crates use `tracing`, `logging_levels` maps errors to a level.
- `localAPI`: an app adds its own functions with an extension trait.
- Options that only matter to the JavaScript build, such as `importMap`.
