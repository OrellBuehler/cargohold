# Port tool

Translates an existing Payload 4 app into a Rust project.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/port`<br>`crates/js`<br>`crates/replay`<br>`packages/recorder` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context) |
| Needed by | The first release |

**State:** steps 1 to 5 and 7 work. 139 configs of Payload's test suites are ported in `crates/testapps/src/apps`, with 993 collections, 5,423 fields and 1,080 of 1,377 functions. Of the 1,231 short ones (up to 15 lines, no package, no promise, no call of Payload) 1,066 convert. Their settings match the originals, except for adapters (rich text, storage, upload transformers, email), plugins, and one name on a `tabs` field. What is left is listed for each file, with what stopped the tool, in `crates/testapps/src/apps/port-report.md`. [The README of the crate](../../crates/port/README.md) explains how it works and how to fill in functions.

The functions were also compared while they run: Payload's own test suites called 849 of them on the original apps, and 726 ports give the same answers to the same calls. 109 are stubs or of a kind that cannot be replayed yet (tasks, workflows, hooks before and after an operation). 14 differ and stay so: twelve hooks of the `hooks` app write the whole config into the document, `inherited-read-versions` reads a variable that only its test can set, and a rule of `validate` changes a nested value of the context to see if that leaks.

## Work, in this order

1. Read: run the original config once under Payload and save the finished config as data. Node runs here, on the developer's machine only.
2. Convert the data model to Rust source, one file per original file, in the same order.
3. Convert short functions by rules, on a TypeScript parser written in Rust (oxc).
4. For every other function write a stub with the original TypeScript next to it.
5. The recorder: a package for the original app that saves the input and output of each function, and a generator that turns recordings into Rust tests.
6. Convert the content of migrations, and list plugins and npm packages that need manual work.
7. A report at the end: what was converted, what is left, and in which file.

## Done when

- It converts the configs of Payload's test suites, and the finished configs match.
- At least the 1,291 short functions in those configs convert, or each exception is listed with a reason.
- It converts the website template so far that only listed stubs remain.

## Watch out

- Priority within this area: the data model first. Every other area needs ported test configs.
- Copy JavaScript's rules where they matter, for example truthiness, `null` against missing, date parsing and string sorting. A small helper library keeps this in one place.
- Recordings can contain personal data. They stay on the developer's machine and out of version control.

## Choices

- The tool reads the running config and the source together. The config says what the values are, the source says which file, variable and function they come from. So spreads, helpers and generated fields come out right without guessing.
- One Rust file for each original file. A collection, global or block becomes a function, and so does a field that is used more than once.
- A setting from `process.env` becomes `env::var`. No value of the machine that runs the tool ends up in the code.
- A function that is not converted answers 501 and names its original, so a test that needs it fails with a clear reason. The original stands above it as a comment.
- A function is converted as a whole or not at all, so nobody has to look for a gap inside of one.
- Functions that threads of other areas wrote by hand for their suites stay as they are, also where the tool could convert them now.
- `cargohold::js` works on Rust's own types and does not wrap them. `args.req.user.prop("role").is("admin")` reads a missing user like `req.user?.role === 'admin'`. Where the original would throw because it reads a property of `undefined`, the port sees a missing value.
- The recorder does not write Rust tests. `cargohold-replay` reads the recordings in one test, so new recordings need no new code.
- A recording names a function by its place in the config, such as `collections.posts.access.read`. The port has the same places, so nothing has to be mapped by hand.
- Functions changed by hand survive the next run. `port.lock.json` holds a hash of each generated item, and the tool replaces only items that still have theirs.
- Nodemailer is replaced while a config is read, because it opens a mail account on the internet.
- The configs under `test/evals` are left out, because they test coding assistants. So is `test/benchmark-blocks`: it generates 600 block types in a loop for one memory measurement.
- `buildConfigWithDefaults` is ported by hand in `crates/testapps/src/defaults.rs`. For now it sets automatic login, languages and the declaration of types.

## Read in Payload

- `test/*/config.ts`
- [`templates/website/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/website/src)
- [`templates/ecommerce/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/ecommerce/src)
- [`packages/codemod`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/codemod)
