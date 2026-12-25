# Speed and first release

Proves the goal on whole apps, measures it, and publishes the first release.

| | |
| --- | --- |
| Stage | 4 |
| Owns | `bench/`<br>`examples/`<br>`docs/`, together with the other areas<br>`README.md` |
| Starts after | [Rich text](rich-text.md), [Official plugins](official-plugins.md), [MongoDB](mongodb.md), [SQLite](sqlite.md) |
| Contracts | [7. Server under test](../contracts.md#7-server-under-test) |
| Needed by | The first release |

## Work, in this order

1. Port the website template, on Postgres, with the port tool. Record what had to be done by hand.
2. Port the ecommerce template the same way.
3. Compare each ported app with its original, once for each user role.
4. Measure start time, memory, throughput and rebuild time against the original.
5. Write the guide for porting an app.
6. Release: signed binaries, crates and the panel files, with a list of all dependencies.

## Done when

- The website template on Postgres gives the same answers as the original, and its browser tests pass.
- The numbers are published with the way to repeat them.

## Watch out

- The templates use MongoDB by default. Switch the original to `@payloadcms/db-postgres` before recording anything.

## Read in Payload

- [`templates/website`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/website)
- [`templates/ecommerce`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/ecommerce)
- [`templates/blank`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/blank)
