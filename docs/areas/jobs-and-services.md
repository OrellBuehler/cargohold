# Jobs and services

Runs background jobs and schedules, sends email and keeps key-value data.

| | |
| --- | --- |
| Stage | 3 |
| Owns | `crates/services` |
| Starts after | [Write path](write-path.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [3. Storage](../contracts.md#3-storage), [4. Request context](../contracts.md#4-request-context) |
| Needed by | [Official plugins](official-plugins.md) |

## State

- **There:** the job queue with tasks, workflows, retries, concurrency keys, cancelling, leases, schedules, crons and its two endpoints, scheduled publishing, email by SMTP, Resend and to the log, the key-value store in the database, on Redis and in memory, and for query presets the check that nobody locks themselves out. `start` in `crates/cargohold` connects all of it, with the same defaults as Payload: the key-value store in the database, and email that is only logged.
- The commands `jobs:run` and `jobs:handle-schedules` belong to the command line in [App definition](app-definition.md), the panel's functions that schedule a publish and list what is scheduled to [Panel, server side](panel-server.md).
- `compat/pass/jobs-and-services.txt` lists what passes.

### Jobs

- A workflow is a function. It calls `args.tasks.run(slug, id, input)` for a task of the config and `args.tasks.inline(id, input, task)` for one written in place. A task that succeeded once is not run again, its output comes from the log of the job.
- `steps([Step::task("send", "1").condition(..).input(..).completes_job(true)])` is Payload's workflow written as a list.
- A handler that panics counts as a failure of its job, and other jobs go on.
- Several servers can run jobs of one database. `crates/services/tests/postgres.rs` starts four of them.

### Where other areas hook in

- **Command line and panel:** the Local API has `queue`, `run`, `cancel` and `handle_schedules`. The server starts the crons of `jobs.auto_run`, commands don't. To run other crons, call `auto_run(&cms, crons, tick)`. `on_schedule(pattern, run)` repeats anything else. `count_runnable_or_active_jobs` counts as Payload's function of the same name.
- **Plugins:** `cms.send_email(message)` sends with the adapter of the config. A new adapter implements `EmailAdapter` or `KvAdapter`.
- **Tests:** `JobQueue::with_clock` gives the queue another clock. The test apps for email log their messages and never send one.

### Different from Payload

- A job never runs twice when another server finishes it at the same moment. Payload looks for a job and then takes it if nobody holds it, which is also true once it is done. Here the job is read again after it was taken, which costs one more query for each run.
- Jobs with the same concurrency key never run at the same time. In Payload two servers that start at the same moment can both take one.
- Several servers queue a scheduled job once. In Payload each server can queue its own copy. With an own `beforeSchedule` hook, the hook alone decides, as in Payload.
- What a run writes about schedules is read again before it is written. Payload loses the entries of jobs that are scheduled in the same run.
- A workflow of steps fails when no step can run and none has completed the job. Payload tries again without end. Steps that run at the same time all finish before the next ones start.
- All jobs of a run finish before an error is returned, and a dropped request does not stop them.
- The cron pattern `*/61` is accepted.
- A scheduled publish fails if the user who planned it no longer exists.
- `override_recipient` also removes `cc` and `bcc`. Payload keeps them, so a test system can still send to real people.
- SMTP with a password needs TLS, unless the server is on the same machine or `ignore_tls` is set.
- Without an adapter, email is logged. Payload's Nodemailer adapter opens a test account at ethereal.email.
- An attachment holds its content. A path or an address is not read.
- A `*` in the key prefix for Redis stands for itself. In Payload it is a pattern, so `clear` deletes the keys of others too.

### Tests that cannot pass as they are

They change the running config, count database calls or never reach the server. These Rust tests in `crates/services/tests` check the same in their place.

| Payload's test | Rust test |
| --- | --- |
| `queues`, a task slug is no longer registered (2) | `unknown_slugs_fail_for_good` in `jobs.rs` |
| `queues`, cron recovery | `crons_go_on_after_an_error` in `jobs.rs` |
| `queues`, running jobs uses minimal db calls | `a_run_needs_few_database_calls` in `jobs.rs` |
| `kv`, in memory and on Redis | `values_are_kept_in_memory`, `values_are_kept_on_redis` and, with `REDIS_URL` set, `values_are_kept_on_a_real_redis` in `kv.rs` |
| `kv` and `query-presets`, no authorship fields in the internal collections | `bun compat/run.ts config` compares the fields of both collections |
| `email-nodemailer`, `overrideRecipientAddress` (2) | `smtp_redirects_every_recipient` in `email.rs` |

`compat/pass/browser/jobs-and-services.txt` lists the 24 browser tests that pass, all of `query-presets`. These are left:

- `query-presets`, "should display multiple relationship values in query preset modal": left out in `packages/panel/excluded.toml`, with the reason.
- `query-presets`, "can save a preset": Payload skips it.
- `queues`: Payload skips both tests outside of Next.js, because they check how Next.js loads the files of handlers.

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
