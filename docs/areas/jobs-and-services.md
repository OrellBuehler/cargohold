# Jobs and services

Runs background jobs and schedules, sends email and keeps key-value data.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/services` |
| Starts after | [Write path](write-path.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [3. Storage](../contracts.md#3-storage), [4. Request context](../contracts.md#4-request-context) |
| Needed by | [Official plugins](official-plugins.md) |

## Work, in this order

1. The job queue: tasks, workflows, retries, concurrency and cancelling, on Payload's tables.
2. Schedules, and scheduled publishing for [Versions and globals](versions-and-globals.md).
3. Email by SMTP and Resend.
4. The key-value store in the database and on Redis.
5. Query presets.

## Done when

- Several servers on one database never run a job twice.
- These Payload suites pass, apart from exclusions listed with a reason in the pass list.

| Suite | Integration tests | Browser tests |
| --- | ---: | ---: |
| `queues` | 111 | 4 |
| `kv` | 4 | 0 |
| `email` | 0 | 0 |
| `email-nodemailer` | 2 | 0 |
| `email-resend` | 0 | 0 |
| `query-presets` | 14 | 26 |

## Watch out

- Payload's TypeScript workflows can resume half way. A Rust workflow needs named steps for the same result.

## Read in Payload

- [`packages/payload/src/queues`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/queues)
- [`packages/payload/src/kv`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/kv)
- [`packages/payload/src/email`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/email)
- [`packages/payload/src/query-presets`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/payload/src/query-presets)
- [`packages/email-nodemailer`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/email-nodemailer)
- [`packages/email-resend`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/email-resend)
- [`packages/kv-redis`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/kv-redis)
