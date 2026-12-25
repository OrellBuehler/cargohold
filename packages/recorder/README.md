# @cargohold/recorder

Saves what the functions of a Payload app get and answer, to check their ports in Rust with [`cargohold-replay`](../../crates/replay/README.md).

Wrap the config of the original app and use it as always, or run its tests:

```ts
import { record } from '@cargohold/recorder'
import { buildConfig } from 'payload'

export default buildConfig(record({ collections: [Posts], secret: process.env.PAYLOAD_SECRET }))
```

Access rules, hooks, validation, conditions, filters, default values, endpoints and labels then write one line for each call to `recordings/app.jsonl`. The app works as before: each function gets the same arguments and its answer is passed on unchanged.

| Option | Default | |
| --- | --- | --- |
| `app` | `app` | The name of the file |
| `folder` | `recordings` | |
| `limit` | `100` | How many different calls of one function are saved |

**Recordings contain what users sent, also names, addresses and session tokens.** Keep the folder out of version control and use the recorder with test data, not in production.

## A line

```json
{"function":"collections.posts.access.read","args":[{"req":{"user":null}}],"result":{"_status":{"equals":"published"}},"at":"2026-01-01T00:00:00.000Z"}
```

- `function` is the place in the config. An entry of a list goes by its `slug` or its number.
- `args` are the arguments before the call. `after` is there when the function changed them, `body` when an endpoint got one.
- A request is cut down to what a function can read from it: user, locale, headers, query, context and the like. Functions, `payload` and fields inside of arguments are left out.
- `{"$undefined": true}` is a missing argument, `{"$number": "NaN"}` a number that JSON lacks, `{"$response": {}}` the answer of an endpoint.
