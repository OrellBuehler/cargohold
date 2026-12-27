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
bun compat/run.ts config                           # compare the finished config and GraphQL schema of every test app
bun compat/run.ts random collections-rest          # random requests to both, on one database
bun compat/run.ts pass                             # what CI runs, once with each --database, postgres, sqlite and mongodb
```

`bun compat/run.ts update` pins the newest release of Payload 4, and `lock` updates the lockfile to match.

`bun compat/run.ts` lists every command and option. Set `PAYLOAD_CHECKOUT` to a folder of your own to run two of these at the same time.

## How it works

Every integration test in Payload starts through one helper, `test/__helpers/int/vitest.ts`. The harness replaces what that helper starts and leaves the tests alone:

- `getPayload` starts `cargohold-testapp <app>`. Operations on the returned object, `payload.db` and `payload.jobs` go to `POST /__test/call`.
- The rest of that object, such as `payload.config`, `payload.logger` and the Drizzle tables in `payload.db`, comes from a Payload that runs no operations. With it a test can look at the rows that Cargohold wrote. Parts that would do Cargohold's work, such as `payload.authStrategies` and migrations, throw an error.
- On SQLite the server holds the file, so SQL that a test runs itself goes through the server too.
- REST and GraphQL requests go to the server as they are.
- The command line tests run `cargohold-testapp <app> --cli -- <arguments>`.
- The tests of `lexical-mdx` call two functions of their app instead of an operation. They run `cargohold-testapp lexical-mdx --markdown`.
- Some tests change a plain value of the config, such as `jobs.deleteJobOnComplete`. Those listed in `overlay/server.ts` are sent to `POST /__test/config`.
- The reset between tests calls `POST /__test/reset`, then runs the suite's seed through the stand-in.

Suites run in parallel, each group with a database of its own. The suites that empty the same storage buckets run one after the other.

An app is named after its config file: `test/fields/config.ts` is `fields`, `test/auth/config.foo.ts` is `auth/config.foo`. A suite whose app is not ported is reported as not run.

A test counts as passed only if it called Cargohold. Tests that pass without a call, such as unit tests of a Payload function, are shown as untouched and cannot be in a pass list. It counts as failed if Cargohold answered "is not implemented yet" to any call during the test, because some tests expect just any error.

A test cannot pass through the stand-in when it replaces a hook, a function or the database adapter while it runs, because that happens in JavaScript. `unreachable/` lists those tests with the error they give, and the untouched ones. They need an adapted version, a Rust test or an exclusion. `mixed` skips them, because some do not undo their change when they fail.

## Files

| Path | Content |
| --- | --- |
| `payload.json` | The pinned Payload commit |
| `payload.lock` | Bun lockfile for that commit. `bun compat/run.ts lock` writes it |
| `services.yml` | The service images by digest, on top of Payload's own compose file |
| `overlay/` | The stand-in. It is copied into the Payload checkout before each run |
| `reference/<database>/` | Every test that passes on real Payload |
| `excluded.toml` | Tests that do not pass on real Payload, with the reason |
| `unreachable/<database>/` | Tests that pass on real Payload but not through the stand-in. `bun compat/run.ts loopback --record` writes them |
| `pass/<area>.txt` | Tests that pass on Cargohold. CI fails if one of them stops passing or leaves the list without a reason |
| `loopback.sh` | Speaks the protocol of `cargohold-testapp`, but runs real Payload. Shows whether a failure comes from the harness or from Cargohold |

## Side by side

`compare` runs each test once on each side, with a database of its own, and records every call, answer, table and stored row. IDs, tokens and times of the run may differ. IDs still have to point to the same document, and a time that is not from today has to be equal. The order of keys in an object is not compared.

## Random requests

`random` starts both servers on one database, lets Payload store random documents in every collection of the app and then, logged in as a user of the admin panel, sends the same random reads to both: lists, counts and single documents with conditions, sorting, pages, depth and selected fields, some of them with damaged query strings. Status and body have to be equal.

- **Report:** each kind of difference once, with the shortest request that still shows it. Payload is asked again before a difference counts.
- **Repeat:** `--seed` with the number from the report stores the same documents and sends the same requests again. `--ask` sends only the request it is given and shows both answers in full, which takes a few seconds:

  ```sh
  bun compat/run.ts random group-by --seed 7 --ask '/pages?limit=-1' --ask '/pages/1?select[title]=false' --ask '{ Pages { totalDocs } }'
  ```

  IDs that are new in every run are written as `document 3 of pages`, which `--ask` understands too.

- **On purpose:** `random.toml` lists the differences that an area has decided on, each with its reason. The report counts them apart. An area adds its own there, after writing them down on its page. With `databases` or `apps` a difference counts only for those. `request` is matched against the decoded request, followed by a line for each condition with its type, such as `relationship not_equals=odd` or `Post_title_operator String like: "a"`.
- **Not compared:** requests that Payload answers with status 500 or not at all. Cargohold only has to answer them.
- **Crashes:** a server that stops or needs more than 20 seconds is started again, and the request is repeated alone before it counts. Cargohold may use 4 GB of memory.
- **Too little:** the run fails when Payload accepts fewer than one in twenty requests or rounds, because the app is then hardly tested. The harness logs in again when a write ended its own login.
- **Compared without order:** the paths that a condition or sort may not use, because Payload lists them in the order in which its checks finish.
- **GraphQL:** a third of the requests are queries made from the schema, with random arguments and fields. The order of lists inside a document is not compared, because Payload answers related documents in the order in which it has loaded them. `Access` and `docAccess…` are not asked, Cargohold answers them differently [on purpose](../docs/areas/graphql.md).
- **SQLite:** only one server can hold the file, so Cargohold gets a copy of it once the documents are there.
- **Left out so far:** collections with uploads, GraphQL mutations, and a document that is listed twice in one relationship. `random.toml` lists whole apps that are left out, with the reason.

## Random writes

`writes` gives each server a database of its own and sends the same random writes to both. Each round creates a document or changes a global, some of them with a file, rich text or a value of the wrong type, then updates, validates, duplicates, restores, reads or deletes it or asks for its access a few times. A fifth of the steps are GraphQL mutations made from the schema. After each write the document is read back, at the end also its versions. Then it is deleted, so rounds do not depend on each other.

- **Report:** each kind of difference once, with the shortest list of writes that still shows it: steps, options, files and fields are taken away as long as the answers differ.
- **Repeat:** `--seed`, as for `random`. `--ask` sends the writes it is given, one for each line of the report, and shows every answer:

  ```sh
  bun compat/run.ts writes fields --seed 7 --ask 'create group-fields {}' --ask 'update group-fields {"group":{"text":"a"}}'
  ```

- **No answer:** when Cargohold stops or gives no answer to one of the documents that are stored at the start, the report shows that call and the run goes on.
- **On purpose:** the differences in `random.toml` count here too, matched against the writes as the report shows them.
- **Files:** Payload saves uploads in the folder of its test app. A run empties that folder first, and apps that share one run one after the other.
- **Not compared:** writes that fail inside Payload, new ids and the current time. Ids and times get a name, so a wrong id still shows. A round ends after a write that only one side refused, because everything after it would differ.
- **Globals:** a round first empties the global in every language, or fills it with the same values where it has required fields. When it differs already after that, the round before left it different: the report shows that round with `read before`.
- **Cleaning up:** when Payload cannot delete a document again, the rounds after it could differ because of what is left. The collection is then no longer written to, and the report says `not run`. The same goes for a global that still differs after a write that failed inside Payload. Payload cannot delete the text ID `1.5`, so no round uses it.
- **SQLite:** Payload works without transactions there. A write that it refuses can leave a document or half of a change behind, so the harness deletes that document and ends the round. No round uses a `createdAt` or `updatedAt` that is no date: Payload stores the text and can no longer read or delete the document. The other databases still get such texts.
- **Login:** in collections with login a round also logs in, with the right or a wrong password, and uses the token for `me`, `refresh-token` and `logout`. It resets passwords, verifies addresses and logs in with API keys. The claims of a token are compared, not its text.
- **Storages in the cloud:** both servers use the same bucket, so each gets files with names of its own. `services` creates the buckets.
- **Left out so far:** registering the first user.
