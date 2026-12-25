# cargohold-template

A headless CMS built with [Cargohold](https://github.com/OrellBuehler/cargohold).

## Start

```sh
docker compose up -d
cargohold dev
```

The API answers on <http://localhost:3000/api>. `cargohold dev` builds the app again when a file changes, and changes the tables in the database to match.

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

```sh
cargohold build
./target/release/cargohold-template migrate
./target/release/cargohold-template start
```

The program needs no other files. `docker build .` puts it into an image.

## Dependencies

`.github/workflows/ci.yml` refuses dependencies that compile or link C, have known security holes, come from somewhere else than crates.io, or contain `unsafe` that nobody reviewed. Reviewed ones that Cargohold itself does not use go into `.github/unsafe-dependencies.txt`, each with a reason.
