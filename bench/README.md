# Speed

The same app on Payload and on Cargohold, on the same machine: Payload's website template with its demo content, on Postgres. [`results/website.json`](results/website.json) has all numbers of the last run.

| | Payload | Cargohold | |
| --- | --- | --- | --- |
| Start until the first answer | 827 ms | 28 ms | 30 times faster |
| Memory after the start | 189 MB | 28 MB | 7 times less |
| Memory after the load below | 682 MB | 62 MB | 11 times less |
| Memory after nine uploads with seven sizes each | 1,030 MB | 179 MB | 6 times less |
| List of 10 posts | 143/s | 361/s | 2.5 times as many |
| Home page with all relations | 193/s | 887/s | 4.6 times as many |
| Titles over GraphQL | 236/s | 830/s | 3.5 times as many |
| An image of 47 KB | 428/s | 3,580/s | 8.4 times as many |
| Change of a category | 74/s | 170/s | 2.3 times as many |
| Login | 91 ms | 65 ms | |
| Upload of an image that gets seven sizes | 1.26 s | 0.63 s | 2 times faster |
| Release build after a change | 7.3 s | 4.4 s | |
| Files to copy to a server | 1,076 MB | 51 MB | `node_modules` and `.next` against one program |

Next.js can leave unused packages out of the files with its `standalone` output. That was not measured.

Payload resizes images with a C library, Cargohold with Rust libraries only. The uploads were measured again on their own after those got faster.

The requests came over 32 connections at once. With one connection an answer takes half as long or less: 3.8 ms instead of 9.2 ms for the list of posts.

## Where Cargohold is not better

| | Payload | Cargohold |
| --- | --- | --- |
| Time until a change of the source is visible while developing | 0.3 s | 1.8 s |
| Build from nothing | 19 s | 6 min 17 s |
| Memory together with a website in Next.js | 333 MB | 337 MB |

- Rust compiles every library once on each machine. After that only the app itself compiles again. The build of Payload does not count `bun install`.
- The template's website stays in Next.js and runs next to Cargohold, so it still needs its memory. The saving is there for an app whose website runs elsewhere, or does not need a server.

## How it is measured

- Payload 4.0.0-beta.15, built with `next build` and started with `next start`. Cargohold in a release build with the panel inside.
- One server at a time. It gets two processors, Postgres and the load generator [wrk](https://github.com/wg/wrk) get the other two. Both servers use the same settings of Postgres and the same data.
- Start time: from starting the program to the first answer that needs the database, ten times.
- Memory: what the processes of the server use together, with shared parts counted once.
- Requests: 3 seconds to warm up, then 8 seconds with one connection and 8 seconds with 32. The answers have the same content on both sides, which [`cargohold compare`](../docs/porting.md#6-compare-with-the-original) checks.
- Time until a change is visible: a rule of a collection changes in the source, and the script asks the development server until it answers by the new rule. Six times.

The last run was on two of four cores of a virtual Intel Xeon with 2.3 GHz. The numbers of two runs differ by up to 20 %, because it shares its processors with other machines.

Link-time optimization is off. Requests were not faster with it, and a release build after a change took 134 s instead of 4 s.

## Repeat it

Needs Linux, Docker, Rust, [Bun](https://bun.sh), Node 24 and wrk, and Payload's repository in `compat/.payload`, which [the compatibility harness](../compat/README.md) sets up.

```sh
bun bench/run.ts --only start,load,upload,website,clean,change --out bench/results/website.json
```

This takes about 15 minutes. `SERVER_CPUS` and `OTHER_CPUS` choose the processors.

`bun bench/limits.ts` checks Cargohold alone against [`limits.json`](limits.json). It runs every night and fails when one is exceeded.
