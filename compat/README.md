# Compatibility harness

Runs Payload's own integration tests, unchanged, against real Payload and against Cargohold. Needs Bun, Node 24, Docker and, for Cargohold, a build of `cargohold-testapp`.

```sh
bun compat/run.ts services                         # download Payload, start the databases and storage emulators
cargo build -p cargohold-testapps
export CARGOHOLD_TESTAPP=$PWD/target/debug/cargohold-testapp

bun compat/run.ts try collections-rest             # run a suite against Cargohold and show what fails
bun compat/run.ts try --area web-and-rest --add    # add the tests that pass to compat/pass/web-and-rest.txt
bun compat/run.ts compare collections-rest         # side by side: answers, stored rows and tables
bun compat/run.ts mixed collections-rest           # both take turns on one database
bun compat/run.ts pass                             # what CI runs
```

`bun compat/run.ts` lists every command and option. Set `PAYLOAD_CHECKOUT` to a folder of your own to run two of these at the same time.

## How it works

Every integration test in Payload starts through one helper, `test/__helpers/int/vitest.ts`. The harness replaces what that helper starts and leaves the tests alone:

- `getPayload` starts `cargohold-testapp <app>`. Calls to the returned object go to `POST /__test/call`.
- REST and GraphQL requests go to the server as they are.
- The reset between tests calls `POST /__test/reset`, then runs the suite's seed through the stand-in.

An app is named after its config file: `test/fields/config.ts` is `fields`, `test/auth/config.foo.ts` is `auth/config.foo`. A suite whose app is not ported is reported as not run.

A test cannot pass through the stand-in when it replaces a hook, a function or the database adapter while it runs, because that happens in JavaScript. `compat/unreachable/` lists those tests with the error they give. They need an adapted version or an exclusion.

## Files

| Path | Content |
| --- | --- |
| `payload.json` | The pinned Payload commit |
| `payload.lock` | Bun lockfile for that commit. `bun compat/run.ts lock` writes it |
| `services.yml` | The service images by digest, on top of Payload's own compose file |
| `overlay/` | The stand-in. It is copied into the Payload checkout before each run |
| `reference/<database>/` | Every test that passes on real Payload |
| `excluded.toml` | Tests that do not pass on real Payload, with the reason |
| `pass/<area>.txt` | Tests that pass on Cargohold. CI fails if one of them stops passing or leaves the list without a reason |
| `loopback.sh` | Speaks the protocol of `cargohold-testapp`, but runs real Payload. Shows whether a failure comes from the harness or from Cargohold |

## Side by side

`compare` runs each test once on each side, with a database of its own, and records every call, answer, table and stored row. IDs, tokens and times of the run may differ. IDs still have to point to the same document, and a time that is not from today has to be equal. The order of keys in an object is not compared.
