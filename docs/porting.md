# Port an app

How to move a Payload 4 app to Cargohold. [examples/website](../examples/website) and [examples/ecommerce](../examples/ecommerce) are Payload's templates after these steps, each with a list of what was done by hand.

The database, uploaded files, `PAYLOAD_SECRET` and passwords stay as they are. Users stay logged in. The original can run until the last step, because it is only read.

## Before you start

- **Payload 4.** An app on version 3 first runs Payload's [upgrade to version 4](https://github.com/payloadcms/payload/blob/main/docs/migration-guide/v4.mdx).
- **Migrations.** On Postgres and SQLite the app has to use migrations, not `push`. If it has none, run `payload migrate:create` once in the original.
- **A copy of the database** for the port, and one for the comparison later.
- **Tools:** Rust, [Bun](https://bun.sh) for the admin panel, and what the original needs to run.

What does not carry over: community plugins, own database adapters, imports from `payload/internal`, and hosting that runs functions instead of programs, such as Vercel. Everything that is in Payload itself and in its official plugins is on the [area pages](areas/README.md), with the differences.

## 1. Convert the config

```sh
cargohold port ../my-app my-app
```

This starts the original config once, reads its source, and creates an app. Its folder `src/app` has one Rust file for each original file, and `src/app/port-report.md` lists what is left. `--config <file>` names the config if the tool does not find it.

The values of `.env` are not copied, because `cargohold dev` changes the tables of the database it finds there. Copy them yourself, with the address of the copied database.

The tool can run again after a change in the original. It keeps every function that you changed.

## 2. Finish the functions

A function that the tool could not convert is a stub that answers with status 501. The original TypeScript stands above it as a comment. Search for `not_implemented` to find them all.

| In Payload | In Rust |
| --- | --- |
| `({ req }) => Boolean(req.user)` | `\|args\| args.req.user.is_some()` |
| `req.payload.find({ collection: 'posts', where, overrideAccess: false, user: req.user })` | `req.cms.find(Find::new("posts").filter(field("title").equals("a")).override_access(false).req(&req)).await?` |
| `data.title?.trim()` | `data.text("title").map(str::trim)` |
| `throw new APIError('No.', 400)` | `return Err(Error::api("No.", StatusCode::BAD_REQUEST))` |
| `process.env.NAME` | `env::var("NAME")` |
| `fetch(url)` | `fetch(url).await?` from `cargohold::js` |

`cargohold::js` holds the rules of JavaScript that a port often needs, such as what counts as true, how dates are read and how texts are sorted. It also has the most used functions of `date-fns`, `lodash`, `slugify`, `nanoid` and `uuid`.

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

This sends the same requests to both as a visitor and as each user: every collection, global, version, file and page of the panel, filters and sorting on every field, and a GraphQL query for every field. With `--writes` it also copies, changes, publishes and deletes documents, which changes both databases. The report groups what differs. Add a pattern to `ignore` only with the reason why the difference is fine.

Run the app's own browser tests too, and click through the panel once.

## 7. Move

1. Stop the original, or make it read-only.
2. Start the port with the original's database, uploads folder and `PAYLOAD_SECRET`. `my-app migrate:status` has to show every migration as run.
3. Point the domain at the new program.

To go back, stop the port and start the original again. Both use the same tables. That works as long as the port has not run a new migration.
