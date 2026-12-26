# Website

Payload's [website template](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/website), ported to Cargohold. It shows what a port looks like, and is the test that a whole app gives the same answers as before.

| Folder | What it is |
| --- | --- |
| `src/app` | The config, access rules, hooks and plugins, in Rust. Written by the port tool and finished by hand |
| `src/seed` | The demo content |
| `panel` | The app's own React components for the admin panel |
| `web` | The website, still Next.js. It asks Cargohold for its content over REST |

## Start

Needs Rust, [Bun](https://bun.sh) and Docker for Postgres. Copy `.env.example` to `.env` and `web/.env.example` to `web/.env`, with the same secrets in both.

```sh
docker compose up -d
(cd ../../packages/panel && bun install)
(cd panel && bun install)
bun ../../packages/panel/build.ts --components panel/components.json --out panel/dist

cargo run -- migrate
cargo run -- start --port 3001
```

In a second terminal:

```sh
cd web
bun install
bun run dev
```

The website is on <http://localhost:3000>, the admin panel on <http://localhost:3000/admin>. Create the first user there, then click "Seed your database" on the dashboard.

For a server, `docker build -f examples/website/Dockerfile .` in the root of the repository makes an image with one program that holds the API and the panel. The website is built and run like any Next.js app.

## Test

With both running:

```sh
cd web && bun run test
```

The files `admin.e2e.spec.ts` and `frontend.e2e.spec.ts` are the template's own browser tests, unchanged. `site.e2e.spec.ts` is new. It checks that a change in the panel shows up on the website, previews of drafts, live preview, redirects, search and the contact form.

To compare the app with the original, start the original on one copy of a database and this app on another, then:

```sh
cargo run -- compare --original http://localhost:3100 --ported http://localhost:3001 --plan compare.json --writes
```

It logs in every user of `compare.json`, sends the same requests to both and lists what differs. Last result, on 2026-12-26: 2,827 requests as a visitor and as an admin over REST and GraphQL, for files, for pages of the panel and for writes. The only differences are the ones that `compare.json` explains under `ignore`. The original answered 53 of them with an error of its own, such as the `Access` query of GraphQL.

## What was done by hand

The port tool converted all 37 functions, 111 fields and the migration in 8 seconds. `port-report.md` is its report. The rest took these steps:

| Step | Size |
| --- | --- |
| Set the options of the five official plugins in `src/app/plugins` | 90 lines |
| Write the endpoint that seeds the demo content in Rust. The content itself is the original's, saved as JSON | 210 lines |
| Check two components of the panel and mark them as safe for the browser. Point the seed button at the new endpoint | 10 lines |
| Replace the Local API in the website with `@payloadcms/sdk`, which `web/src/utilities/payload.ts` sets up | 16 new lines, 21 changed lines in 12 files |
| Send `/admin` and `/api` from the website to Cargohold, in `web/next.config.ts` | 4 lines |
| Replace `revalidatePath` and `revalidateTag` in hooks with a call of the website, in `src/revalidate.rs` and `web/src/app/(frontend)/next/revalidate` | 60 lines |

## What is different

- The website asks as a visitor, and as the logged-in user in a preview. The original skips the access rules in the archive block and the search. Its home page shows posts that were never published.
- The seed button also works after someone sent the contact form. The original fails on Postgres then, because it deletes the form before its submissions.

The original has one more bug, and this port has it too: when a post has a draft that is newer than the published version, taking the post offline does not refresh its page on the website.

## License

The code comes from Payload's template and is under [Payload's MIT license](LICENSE-payload.md).
