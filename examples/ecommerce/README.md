# Shop

Payload's [ecommerce template](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/ecommerce), ported to Cargohold. It uses the ecommerce plugin, has customers who log in and guests who order without an account. The [website](../website) is the simpler example.

| Folder | What it is |
| --- | --- |
| `src/app` | The config, access rules, hooks and plugins, in Rust. Written by the port tool. Only two folders are set by hand |
| `src/seed` | The demo content |
| `src/guest_orders.rs` | Two endpoints that show guests their orders |
| `panel` | The app's own React components for the admin panel |
| `web` | The shop, still Next.js. It asks Cargohold for its content over REST |

## Start

Needs Rust, [Bun](https://bun.sh) and Docker for Postgres. Copy `.env.example` to `.env` and `web/.env.example` to `web/.env`, with the same secrets in both.

```sh
cargo install --path ../../crates/cli
docker compose up -d
cargohold migrate
cargohold dev --port 3001
```

In a second terminal:

```sh
cd web
bun install
bun run dev
```

The shop is on <http://localhost:3000>, the admin panel on <http://localhost:3000/admin>. Create the first user there, then click "Seed your database" on the dashboard. To pay for an order, put the test keys of a Stripe account into both `.env` files.

For a server, `docker build -f examples/ecommerce/Dockerfile .` in the root of the repository makes an image with one program that holds the API and the panel. The shop is built and run like any Next.js app.

## Test

With both running:

```sh
cd web && bun run test:e2e
```

`shop.e2e.spec.ts` is new. It checks products and search, that a published change shows up at once, previews of drafts, the orders and addresses of customers, and the order link for guests. `frontend.e2e.spec.ts` has the template's own tests. Before we changed them, we ran the 16 that need no Stripe account against the original and against this port, each on an empty database. The same 12 pass with both. Of the other four, which no longer fit the template, we repaired three and removed the one for a search page that is gone. We also removed the four tests that need a Stripe account, so nothing here tests a payment.

To compare the app with the original, start the original on one copy of a database and this app on another, both with the demo content and an admin `dev@example.com` with the password `test`. Then:

```sh
cargohold compare --original http://localhost:3100 --ported http://localhost:3001 --plan compare.json --writes
```

Last result, on 2026-12-26: 4,871 requests as a visitor, as a customer and as an admin over REST and GraphQL, for files, for pages of the panel and for writes. The only differences are the ones that `compare.json` explains under `ignore`. The original answered 78 of them with an error of its own, such as the `Access` query of GraphQL.

## What was done by hand

`cargohold port` converted the config with all 48 functions, 118 fields, the options of the three official plugins and the migration in 2 seconds. [Its report](src/app/port-report.md) lists nothing that is left. The rest took these steps:

| Step | Size |
| --- | --- |
| Set the folders for uploads and for the generated types | 2 lines |
| Write the endpoint that seeds the demo content in Rust. The content itself is the original's, saved as JSON | 300 lines |
| Write the two endpoints for orders of guests. The website of the original does this with the Local API, past the access rules | 100 lines |
| Check the components of the panel. Point the seed button at the new endpoint | 10 lines |
| Replace the Local API in the shop with `@payloadcms/sdk` | 35 new lines, 24 changed files |
| Send `/admin` and `/api` from the shop to Cargohold, in `web/next.config.ts` | 4 lines |
| Add a route to the shop that the ported hooks call instead of `revalidatePath` | 24 lines |

## What is different

- Searching for products by text works. The original fails on Postgres, because it searches the rich text of the description as if it were plain text.
- A preview needs a login. The original shows drafts to anyone who has the preview link.
- The shop builds with its types checked. The original skips the check, and has errors for number ids.
- After a product was left as a draft with a slug of its own, new products can be created. The original gives the next product a slug that is taken, and fails.

The contact form shows no fields to visitors, in the original too, because only admins can read forms.

## License

The code comes from Payload's template and is under [Payload's MIT license](LICENSE-payload.md).
