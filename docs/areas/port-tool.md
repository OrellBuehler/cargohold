# Port tool

Translates an existing Payload 4 app into a Rust project.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/port`<br>`packages/recorder` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context) |
| Needed by | The first release |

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

## Read in Payload

- `test/*/config.ts`
- [`templates/website/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/website/src)
- [`templates/ecommerce/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/ecommerce/src)
- [`packages/codemod`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/codemod)
