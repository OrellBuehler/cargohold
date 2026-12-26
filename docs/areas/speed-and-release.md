# Speed and first release

Proves the goal on whole apps, measures it, and publishes the first release.

| | |
| --- | --- |
| Stage | 4 |
| Owns | `bench/`<br>`crates/compare`<br>`examples/`<br>`docs/`, together with the other areas<br>`README.md` |
| Starts after | [Rich text](rich-text.md), [Official plugins](official-plugins.md), [MongoDB](mongodb.md), [SQLite](sqlite.md) |
| Contracts | [7. Server under test](../contracts.md#7-server-under-test) |
| Needed by | The first release |

## State

- **Website template:** ported in [`examples/website`](../../examples/website), with a list of what was done by hand. Compared with the original in 2,827 requests as a visitor and as an admin. What differs is explained in `compare.json`. The template's five browser tests pass, and seven more that go through the website and the panel.
- **Ecommerce template:** ported in [`examples/ecommerce`](../../examples/ecommerce). Compared with the original in 4,871 requests as a visitor, as a customer and as an admin. The same template tests pass as with the original. Payments with Stripe were not tested here.
- **Comparing:** every app has the command `compare`. It is in `crates/compare` and sends the same requests to the original and to the port. [The guide](../porting.md#6-compare-with-the-original) explains it.
- **Speed:** [`bench`](../../bench) has the numbers and the script that measures them again.
- **Guide for porting an app:** [`docs/porting.md`](../porting.md).
- **Release:** [`docs/release.md`](../release.md). A tag builds the tool, the panel and the list of dependencies, signs them and leaves a draft.
- **Missing:** the libraries on crates.io, which wait for the makers of the MongoDB driver.

Choices:

- The website stays in Next.js and asks Cargohold over REST. The template's pages use React on the server, which Cargohold does not run.
- The tool `cargohold` brings the source of the panel along. It builds the panel with Bun when an app has its own components, and unpacks the finished one from its release otherwise.
- The tool for Linux is built for musl, so one program runs on every distribution.
- A release is signed by GitHub, so there is no key that can get lost.

Differences from Payload that the comparison found:

- A wrong `createdAt` or `updatedAt` answers 400 and names the field. Payload fails with 500.
- `exists` works on `<field>.relationTo` and `<field>.value` of a relationship to several collections.
- A filter on a field inside of blocks looks in all block types that have it. Payload takes the first.
- `like` on a rich text field works on Postgres. Payload fails with a database error.
- GraphQL gives related documents in the order in which they are stored. Payload gives them in the order in which they finished loading, so `compare` ignores the order there.
- The slug of a new document is free in the drafts and in the collection. Payload looks only at the drafts, so after a draft got another slug, creating a document in the panel fails.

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
