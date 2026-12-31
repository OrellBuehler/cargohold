# Port an app

How to move a Payload 4 app to Cargohold. [examples/website](../examples/website) and [examples/ecommerce](../examples/ecommerce) are Payload's templates after these steps, each with a list of what was done by hand.

The database, uploaded files, `PAYLOAD_SECRET` and passwords stay as they are. Users stay logged in. The original can run until the last step, because it is only read.

## Before you start

- **Payload 4.** An app on version 3 has to be [upgraded first](#from-payload-3).
- **Migrations.** On Postgres and SQLite the app has to use migrations, not `push`. If it has none, run `payload migrate:create` once in the original.
- **A copy of the database** for the port, and one for the comparison later.
- **Tools:** Rust, [Bun](https://bun.sh) for the admin panel, and what the original needs to run.

- **Patches of packages.** If the app changes Payload or another package with `patch-package` or pnpm, the port has nothing of that. Its report names the patches it finds. Look at each one: Payload 4 or Cargohold may not need it any more, or it has to become part of the app.

What does not carry over: community plugins, own database adapters, imports from `payload/internal`, and hosting that runs functions instead of programs, such as Vercel. Everything that is in Payload itself and in its official plugins is on the [area pages](areas/README.md), with the differences.

### From Payload 3

`npx @payloadcms/codemod upgrade` installs version 4 and changes most of the code. Payload's [guide](https://github.com/payloadcms/payload/blob/main/docs/migration-guide/v4.mdx) has the rest, also in which order the database has to be migrated. Start the upgraded app on a copy of the database before you port it.

The guide leaves out four things: the publish status, locks, folders and the depth of the user.

**Publish status.** In version 4 a document has a status for each language when its collection or global has translated fields. The migrations of the guide make all these documents drafts, so they go offline. The predefined migration `localize-status`, created after `row-ids` and before the ordinary migration, keeps the status of each version. But it still makes a published document a draft when there is a newer draft of it, or in languages without a translation, and it fails when a global has drafts and translated fields.

So note what is published before the first migration. On Postgres:

```sql
create schema was_published;
do $$
declare name text;
begin
  for name in select table_name from information_schema.columns
    where table_schema = 'public' and column_name = '_status'
  loop
    execute format('create table was_published.%I as
      select id from public.%1$I where _status = ''published''', name);
  end loop;
end $$;
```

And publish it again after the last one:

```sql
do $$
declare name text;
begin
  for name in select kept.table_name from information_schema.tables kept
    join information_schema.columns status on status.table_schema = 'public'
      and status.table_name = kept.table_name || '_locales' and status.column_name = '_status'
    where kept.table_schema = 'was_published'
  loop
    execute format('insert into public.%I (_locale, _parent_id, _status)
      select locale, id, ''published''
      from was_published.%I, unnest(enum_range(null::public._locales)) locale
      on conflict (_locale, _parent_id) do update set _status = excluded._status',
      name || '_locales', name);
  end loop;
end $$;
drop schema was_published cascade;
```

A document that was published in only one language is then published in all of them, which is what visitors saw in version 3. Other databases need the same two steps. Cargohold's own `localize-status` keeps published documents online without them.

**Locks.** On Postgres `row-ids` converts all tables of arrays and blocks in one transaction, and holds its locks until the end. An app with 648 tables needed 11,229 locks. A server with default settings has room for 6,400 and a bit more. Beyond that the migration fails with "out of shared memory" and changes nothing. Raise the limit before you migrate, and restart the server:

```sql
alter system set max_locks_per_transaction = 512;
```

The room is this number times `max_connections`. Hosted databases have it among their parameters. After the migration it can go back to 64.

**Folders.** `folders` in the config and `folders: true` in a collection became a collection of the app and a field. With the names that version 3 used, the folders in the database stay as they are:

```ts
import { createFolderField, type CollectionConfig } from 'payload'

export const Folders: CollectionConfig = {
  slug: 'payload-folders',
  admin: { useAsTitle: 'name' },
  fields: [{ name: 'name', type: 'text', index: true, required: true }],
  folders: { collectionSpecific: { fieldName: 'folderType' }, parentFieldName: 'folder' },
}

export const Media: CollectionConfig = {
  slug: 'media',
  fields: [createFolderField({ relationTo: 'payload-folders' })],
}
```

If the old config had its own `slug` or `fieldName` for folders, use those, and without `collectionSpecific` there leave it out here too. In version 3 only users of the admin panel could read and change folders. Give the new collection access rules when the app has other users as well.

**The depth of the user.** Version 3 loaded the relationships of `req.user` with the default depth. Version 4 sets `auth.depth` to 0 when the app does not set it, although the guide says that it has no default. So a role in its own collection is only an id in `req.user`, and a check such as `req.user.role?.name === 'editor'` says no without an error. Set the depth in the collection of the users:

```ts
auth: { depth: 1 },
```

To check it, compare the answers of `/api/access` for a user with a role before and after the upgrade.

## 1. Convert the config

```sh
cargohold port ../my-app my-app
```

This starts the original config once, reads its source, and creates an app. Its folder `src/app` has one Rust file for each original file, and `src/app/port-report.md` lists what is left. `--config <file>` names the config if the tool does not find it.

The folder `public` is copied, without the uploads in it. The server sends its files like Next.js does, so `public/favicon.ico` is at `/favicon.ico`. The program looks for the folder where it is started.

The values of `.env` are not copied, because `cargohold dev` changes the tables of the database it finds there. Copy them yourself, with the address of the copied database.

The tool can run again after a change in the original. It keeps every function that you changed.

## 2. Finish the functions

A function that the tool could not convert is a stub that answers with status 501. The original TypeScript stands above it as a comment. Search for `not_implemented` to find them all.

| In Payload | In Rust |
| --- | --- |
| `({ req }) => Boolean(req.user)` | `\|args\| args.req.user.is_some()` |
| `req.payload.find({ collection: 'posts', where, overrideAccess: false, user: req.user })` | `req.cms.find(Find::new("posts").filter(field("title").equals("a")).override_access(false).req(&req)).await?` |
| `data.title?.trim()` | `data.text("title").map(str::trim)` |
| ``req.payload.db.drizzle.execute(sql`… ${id}`)`` | `req.cms.drizzle().execute(sql("… $1", [id])).await?` |
| `throw new APIError('No.', 400)` | `return Err(Error::api("No.", StatusCode::BAD_REQUEST))` |
| `process.env.NAME` | `env::var("NAME")` |
| `fetch(url)` | `fetch(url).await?` from `cargohold::js` |

`cargohold::js` holds the rules of JavaScript that a port often needs, such as what counts as true, how dates are read and how texts are sorted. It also has the most used functions of `date-fns`, `lodash`, `slugify`, `nanoid` and `uuid`.

Check the code that looks for errors of the database. Payload 4 has the database's own code, such as `23505` for a value that exists already, in `error.cause.code` and not in `error.code`. When `payload.create` meets such a value, it throws a `ValidationError` that has no code at all. The port behaves the same, so a check that does nothing in the original does nothing in Rust either.

Be careful when you repair such a check. On Postgres, a refused statement has already cancelled the whole transaction, with everything that the request wrote before. Payload can then still answer with success although all of that is lost. Cargohold answers with an error instead. So look for the value first, write it with `ON CONFLICT DO NOTHING`, or give the call no `req`, then it has a transaction of its own that can fail alone.

A function that reads a file finds it in the folder of the Rust app, without the original's `src`. The report lists these files under "Files". Copy them.

For an npm package that a hook uses, look for a Rust library or call the service over HTTP. Add no library that brings C code.

To check a function against the original, wrap the original's config with the [recorder](../packages/recorder), use the app for a while, and let [`cargohold-replay`](../crates/replay) repeat what it saved.

## 3. Check the plugins

Payload's official plugins are in `cargohold::plugins`, and the tool converts their options. The names are the same, in Rust's spelling:

```rust
use cargohold::plugins::redirects::{RedirectsOptions, redirects_plugin};

config.plugin(redirects_plugin(
    RedirectsOptions::new().collections(["pages", "posts"]),
))
```

The app's own setup of Sentry or OpenTelemetry, such as `Sentry.init` in `instrumentation.ts`, becomes a few [environment variables](monitoring.md).

A community plugin has to be written in Rust. `Plugin::new` takes a function that changes the config.

## 4. Build the admin panel

Skip this step if the app has no React components of its own.

The port lists the app's components in `src/app/components.json`. Create a folder `panel` next to `src`:

- Move the list there, copy the components next to it, and adapt the paths in the list.
- Add a `package.json` with the npm packages that they use, and run `bun install`.
- Put the app's own styles for the panel into `custom.css`.

In Payload some of them run on the server. Here all run in the browser, where everyone can read their code, even without a login. So the build stops until someone has looked at each of those and marked it:

```json
"@/components/BeforeLogin#default": {
  "component": "./BeforeLogin.tsx#default",
  "browserSafe": true
}
```

A component that loads data or uses a secret needs a change first. Put that part into an endpoint and let the component ask it.

`cargohold dev` and `cargohold build` find the folder and build the panel with it. This needs Bun.

Until then the panel shows Payload's standard component in place of each of the app's own. The browser's console names the missing ones.

## 5. Connect the website

A website in Next.js that used the Local API keeps running as its own app. It gets its content over REST:

```ts
import { PayloadSDK } from '@payloadcms/sdk'

export const payload = new PayloadSDK<Config>({ baseURL: `${process.env.CARGOHOLD_URL}/api` })
```

- **Rights.** The Local API skips the access rules, REST does not. `payload.find` now asks as a visitor. For previews, send the user's cookie along. When the website needs more, write an endpoint that checks the request itself, [like the shop does](../examples/ecommerce/src/guest_orders.rs) for orders of guests.
- **Addresses.** Send `/admin` and `/api` to Cargohold with `rewrites` in `next.config.ts`, so logins and links keep working on one domain.
- **Cached pages.** Hooks cannot call `revalidatePath` any more, because the cache is in another program. In the port they call a route of the website instead, once `REVALIDATE_URL` and `REVALIDATE_SECRET` are set. [This route](<../examples/website/web/src/app/(frontend)/next/revalidate/route.ts>) can be copied.
- **Types.** `cargohold generate:types` writes the same `payload-types.ts` as before.

## 6. Compare with the original

Start the original on one copy of the database and the port on another. List the users to log in, one for each role, in `compare.json`:

```json
{
  "users": {
    "admin": { "email": "admin@example.com", "password": "…" },
    "editor": { "email": "editor@example.com", "password": "…" }
  },
  "requests": [{ "path": "/api/my-endpoint" }],
  "ignore": { "filesize": "Images have the same size and format, but other bytes" }
}
```

```sh
my-app compare --original http://localhost:3100 --ported http://localhost:3001 --plan compare.json --writes
```

This sends the same requests to both as a visitor and as each user: every collection, global, version, file and page of the panel, filters and sorting on every field, and a GraphQL query for every field. With `--writes` it also copies, changes, publishes and deletes documents, which changes both databases. The report groups what differs. Two things it leaves out, because Payload's answers on SQL databases are no use there: it does not ask for `not_equals` and `exists` on `blockType` and `relationTo` ([what differs](areas/postgres.md#what-differs-from-payload-on-purpose)), and an empty page may say `limit: 0` where Payload leaves out `limit`. Add a pattern to `ignore` only with the reason why the difference is fine.

Run the app's own browser tests too, and click through the panel once.

## 7. Move

1. Stop the original, or make it read-only.
2. Start the port with the original's database, uploads folder and `PAYLOAD_SECRET`. `my-app migrate:status` has to show every migration as run.
3. Point the domain at the new program.

To go back, stop the port and start the original again. Both use the same tables. That works as long as the port has not run a new migration.
