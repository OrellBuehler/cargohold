# cargohold-template

A headless CMS built with [Cargohold](https://github.com/OrellBuehler/cargohold).

## Start

```sh
docker compose up -d
cargohold dev
```

The API answers on <http://localhost:3000/api>. `cargohold dev` builds the app again when a file changes, and changes the tables in the database to match.

<http://localhost:3000/api/mcp> is an [MCP](https://modelcontextprotocol.io) server, where other programs read and change the content with the rights of a logged-in user. Remove `mcp_plugin` from `src/config.rs` if you don't need it.

The settings of this computer are in `.env`, which is not committed. `.env.example` lists what they are.

## Change the content

Collections are in `src/collections`, the rest of the settings in `src/config.rs`. After a change:

```sh
cargohold generate:types            # TypeScript types for the website, in payload-types.ts
cargohold generate:graphQLSchema    # the GraphQL schema, in schema.graphql
cargohold generate:rust-types       # structs for the app's own code, in src/generated_types.rs
cargohold migrate:create add-posts  # the change of the tables, in src/migrations
```

`cargohold help` lists all commands, `cargohold help migrate:create` explains one.

## Run it on a server

A server only changes its tables with migrations. Create the first one before the first build:

```sh
cargohold migrate:create first
cargohold build
./target/release/cargohold-template migrate
./target/release/cargohold-template start
```

The program needs no other files, except for the folder `public` if the app has one: the server sends what is in it, so `public/favicon.ico` is at `/favicon.ico`. To put it into an image:

```sh
cargohold panel
docker build -t cargohold-template .
```

[Monitoring](https://github.com/OrellBuehler/cargohold/blob/main/docs/monitoring.md) with OpenTelemetry, Sentry or GlitchTip is built in on request, and turned on with environment variables:

```sh
cargohold build --features otel,sentry
docker build --build-arg FEATURES=otel,sentry -t cargohold-template .
```

A tag such as `v1.0.0` publishes one image for each combination to the packages of the repository, see `.github/workflows/images.yml`.

## Change the admin panel

The app's own React components go into the folder `panel`, with a list of them in `panel/components.json` and styles in `panel/custom.css`. Building them needs [Bun](https://bun.sh).

## Dependencies

`.github/workflows/ci.yml` refuses dependencies that compile or link C, have known security holes, come from somewhere else than crates.io, or contain `unsafe` that nobody reviewed. Reviewed ones that Cargohold itself does not use go into `.github/unsafe-dependencies.txt`, each with a reason.
