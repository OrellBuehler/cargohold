# cargohold-port

Converts a Payload 4 app to Rust. Node has to be installed on the machine that runs it, and the app's packages too.

```sh
cargohold-port <folder> <config>... --out <folder> [--module crate::apps] [--data <folder>]
```

`<folder>` is the root of the original source, each `<config>` a file in it that exports a config. The result is one Rust file for each original file, `port-report.md` with everything that is left to do, and `port.lock.json`, which belongs into version control.

## After the first run

Look for `Not ported yet` in the code, or go through the report. A function that was not converted looks like this:

```rust
// Not ported yet: hooks/collections/ChainingHooks/index.ts:5
//
// ({ doc }) => ({
//   ...doc,
//   text: `${doc.text}!`,
// })
fn append_text_hook(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/ChainingHooks/index.ts:5"))
}
```

Write the body, name the argument and remove the comment. Keep the name of the function. The tool can run again at any time: it leaves every function alone that differs from what it wrote, and updates the others.

## Payload's test configs

`crates/port/testapps.sh` converts the configs in `testapps.txt` to `crates/testapps/src/apps`, builds them and compares the settings of each app with the original. It needs Payload in `compat/.payload`, see [compat/README.md](../../compat/README.md). Known differences are listed in `compare.py` with a reason, any other fails the script.

## How the code is put together

| Module | Does |
| --- | --- |
| `project`, `instrument` | Parse the source with oxc and mark each object, array and function with its place |
| `graph`, `reader/read.mjs` | Run the configs once in Node and read the finished objects with their marks |
| `shapes` | Tables of Payload's options: which setter each one becomes and how its value is written |
| `emit`, `closure`, `module` | Write the Rust code: one module for each file, names, imports, stubs |
| `merge`, `output`, `rust` | Format, keep what was changed by hand, write files, report and lock file |
