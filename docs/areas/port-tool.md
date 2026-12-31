# Port tool

Translates an existing Payload 4 app into a Rust project.

| | |
| --- | --- |
| Stage | 2 |
| Owns | `crates/port`<br>`crates/js`<br>`crates/replay`<br>`packages/recorder` |
| Starts after | [First slice](first-slice.md) |
| Contracts | [1. App definition](../contracts.md#1-app-definition), [4. Request context](../contracts.md#4-request-context) |
| Needed by | The first release |

**State:** all steps work. 139 configs of Payload's test suites are ported in `crates/testapps/src/apps`, with 994 collections, 5,649 fields and 1,378 of 1,570 functions. Of the 1,395 short ones (up to 15 lines, no package, no promise, no call of Payload) 1,284 convert. Of all that the tool left, 179 were written by hand. Their settings match the originals, except for storages that an app wrote itself, plugins that the test of `plugin-mcp` adds, and one name on a `tabs` field. The suites of the official plugins run on the options that the tool wrote, and pass all 693 tests on their list. The finished configs, with the editors of rich text fields, are the same as Payload's in all test apps. What is left is listed for each file, with what stopped the tool, in `crates/testapps/src/apps/port-report.md`. [The README of the crate](../../crates/port/README.md) explains how it works and how to fill in functions.

Four of Payload's templates are ported next to them, in `templates`:

| Template | Functions | Left |
| --- | --- | --- |
| Blank | 1 of 1 | nothing |
| Website | 44 of 44 | nothing |
| Ecommerce | 48 of 48 | nothing |
| With Postgres | 1 of 1 | nothing |

The test configs contain few functions like those of real apps. So four small apps in `crates/port` hold 214 of them: `example` (emails, webhooks, calls to other servers, transactions, CSV files, cookies, reports by day, paths of nested pages), `store` (roles, prices, order numbers, stock, reminders, rate limits, values in memory), `booking` (own error classes, free times, web addresses, a plugin of the app, settings and requests that `zod` checks, a CSV file with functions in its list of columns) and `club` (a login by link and by another service, functions that take functions, classes, feeds, an import, a log of changes, a shop with its own SQL, locks and transactions, permissions and languages of the config, a plugin of the app after an official one). All of them convert. `crates/port/samples` holds 475 small functions that use JavaScript in many different ways. Their ports give the same answers as the originals in Node, and a test checks that on every change.

The ported website template was started on MongoDB as `cargohold port` writes it, without a change by hand. These were tried: signing up, pages, posts in the search, forms with their email, redirects, and the calls that refresh the website.

Three of the small apps were also compared as a whole. `crates/port/check.sh` starts the original in Node and the port next to each other and sends both the same requests: 188 to `booking` on SQLite, 117 to `store` on MongoDB and 268 to `club` on Postgres, including emails and requests to other servers. All answers are the same.

The components of the templates for the admin panel are listed in `components.json`, and the panel builds with those of the website template.

The functions were also compared while they run: Payload's own test suites called 849 of them on the original apps, and 763 ports give the same answers to the same calls. 63 are stubs, change documents with the Local API, or are of a kind that cannot be replayed yet (tasks, workflows, hooks before and after an operation). 23 differ and stay so: twelve hooks of the `hooks` app write the whole config into the document, four access rules read a variable that only their test can set, and three rich text fields load uploads that are not in the recording. A rule of `validate` changes a nested value of the context to see if that leaks. Two functions make a random id, and one writes the HTTP method, which Rust also has when no HTTP request came in.

The migrations of Payload's templates and test suites are converted too, and every SQL statement in them comes out the same as the original sends it. The functions of Payload's own migrations become the steps that Cargohold has for them. What is left are the five of `examples` that fill in example content with the Local API. The migration of `with-postgres` was run and rolled back on a real database.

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
- Both sides of a choice that depends on the environment are read and written, such as `process.env.PREVIEW ? a : b`. So the Rust code does not depend on the variables that are set while the tool runs. A choice inside of a function that builds a config, or an `if`, is read as it is during the port, and the report names it.
- `NODE_ENV` is `production` in a release build and `development` in a debug build unless it is set, because `next start` and `next dev` set it. Otherwise a rule such as `secure: process.env.NODE_ENV === 'production'` would be off on the server, and nobody would notice.
- A function that is not converted answers 501 and names its original, so a test that needs it fails with a clear reason. The original stands above it as a comment.
- A function is converted as a whole or not at all, so nobody has to look for a gap inside of one.
- The report lists every reason why a function was not converted. After the first one the tool goes on with a value of which it knows nothing, and says nothing about what depends on that value. So each reason counts, but one can hide another.
- What the tool found out about a function of the app is kept and used again wherever that function is called in the same way. A function that failed four times for the same reason is not tried again. The steps for one function are counted, not timed, so the result is the same on every machine.
- SQL of the app stays text with parameters, and is not checked. An error of the database looks like the one that Drizzle throws, with the database's own error in `cause`, because apps read `cause.code`.
- `BigInt` becomes Rust's `i128`. JavaScript has no limit, but the numbers of real apps, such as keys for locks of the database, fit into 64 bits. A larger one is an error and never a wrong number.
- A `Promise.race` of some work and a time limit goes on with the work after the limit, as in Node, and its result is lost. A race of anything else is left to do by hand.
- A function that starts itself again with `setTimeout` becomes a loop in the background that sleeps. Rust has no function that can be given to a timer again and again and still owns its data.
- `req.transactionID` in work that goes on after the request asks the transaction itself whether it is still open. In Payload the request loses its number at the end, but a copy of a request in Rust does not see that.
- An object of functions that a helper makes, such as a typed client around `payload`, disappears. Each call of it becomes the call that its function makes, so nothing has to hold functions while the app runs.
- The host in `new URL(req.url)` is the one of `serverURL`, or of the `Host` header without it. A server behind a proxy does not know its own address, and Next.js reads the same header.
- An error of the app keeps its own properties and its cause, also what `JSON.stringify` shows of it. The numbers in `errno` differ between systems, so a function that reads them is not converted.
- A date that can be missing is an `Option<f64>`, the milliseconds. A comparison takes `null` as 0 and `undefined` as `NaN`, as in JavaScript.
- A number that is kept in a list, an object or a variable becomes `null` if it is `NaN` or `Infinity`, because JSON has neither. So the tool follows where a number comes from and reads such a `null` as `NaN` again. A function stays by hand where a value can also be a real `null`, or where `Infinity` would be kept.
- An `undefined` inside of a list is `null` as well, as in JSON. A function that asks for the difference stays by hand unless the tool can leave the item out before it is kept.
- A copy of a request, `{ ...req, transactionID }`, shares the user and the context with the original. It has no headers and no method, because JavaScript does not copy those either. Payload gives it empty headers as soon as an operation gets it, so `has_headers(&req)` asks the request itself when the app tests for them. A request that the app itself starts, without HTTP, has headers but no method.
- What an app keeps for a request in a `WeakMap` or `WeakSet` is in `req.marks`, under the name of the file and the variable. A nested operation with the same request sees it, a copy of the request does not, as in JavaScript.
- An error that a function goes through like any value, such as along its causes, becomes a value with the parts that JavaScript sees. Rust cannot throw such a value again, so a function that throws one of the causes stays by hand. The cause of an error of Payload that keeps none there, such as a failed upload, is the Rust error behind it.
- `payload.db.tables[slug]` asks the database whether the table exists. Payload looks into its schema, which is the same once the migrations ran.
- A file of the app is looked up in the folder of the Rust app, without the original's `src`. The report lists the files, because the tool copies none.
- A function that another one makes at the top of a file, such as `const send = makeSender('shop')`, becomes a function of its own with the values it was made with.
- A variable that a given function changes while the outer one waits stands behind a lock, `Common`. In JavaScript both work on the same variable, and Rust allows that only with a lock. What only reads it borrows it.
- A file outside of the app's folder, such as one of a shared package in a monorepo, gets a module with its folders: `../shared/src/hooks.ts` becomes `shared/src/hooks.rs`.
- `Promise.all` runs its calls one after the other. Rust would need every one of them to own its data, and calls in one transaction wait for each other anyway.
- A hook that changes `data` and returns nothing returns the changed document in Rust, because Payload goes on with the object that the hook changed.
- A list of the app that holds functions, such as the columns of a table, is gone through while the tool runs. The port has one line for each entry and no list any more.
- `value instanceof Date` is false for a value of a document, because there a date is a text in Rust.
- A property that is set to `undefined` is not there in Rust. So `Object.keys(…)` does not list it.
- A function that changes a value which is also kept in another place is not converted. The copy in Rust would not change with it, and nobody would notice. `translate/copies.rs` follows a value through variables, parts of shallow copies, lists, Maps and the app's own helpers, in both directions: a changed copy, and a copy that is read after its original changed. It also sees when two parts of what a helper returns share objects. What it cannot follow, such as a value that a package gives back, counts as new.
- Two objects are only compared with `===`, `includes` or `indexOf` where both are read from the same place in memory. If one of them is a copy, the function is not converted.
- The app's own plugins run while its config is read, so what they add is ported like the rest. Payload's official ones do not run, because Cargohold has its own. An own plugin that stands after official ones gets the collections that these add, and what it changes in them becomes a plugin in the port.
- A function in the options of an official plugin that changes its fields, such as `overrides.fields` of redirects, gets the plugin's fields once while the tool runs. The port changes only what is different afterwards. A function that decides by the field's type or name is gone then, but nothing is lost, because the plugin always has the same fields.
- The options of the plugin for Sentry lose their client, because Cargohold sends errors to Sentry itself. It reads `SENTRY_DSN`.
- A call of Stripe's package, such as `stripe.customers.retrieve(id)`, becomes `stripe.call("customers.retrieve", …)`, because there is no list of all its functions in Rust.
- A filter that compares with a missing value, such as `{ author: { equals: req.user?.id } }` without a user, only finds documents without an author. In a Rust document the missing value would leave no trace, and the filter would find everything.
- A variable, `Map`, `Set` or object that changes while the app runs becomes a `Shared` value behind a lock. A function holds it only between two waits, which is when nothing else runs in JavaScript either. Several values are always locked in the same order, so no request blocks another one for good. Rust's own `MutexGuard` cannot be in a function that waits, even when it was given back before, so `cargohold::js` has a small one that can.
- A `setInterval` that runs while the app's files are loaded becomes a hook that starts it with the app. In Payload it also runs during commands such as `payload migrate`, here only on the server. Other work at the top of a file, such as `process.on(…)` or `Sentry.init(…)`, is in the report as left to do.
- An interval waits for its work before it starts again. In Node, slow work can run several times next to each other.
- `Promise.allSettled` runs its calls one after the other too, and keeps the errors.
- `revalidatePath` and `revalidateTag` clear a cache of Next.js that the server does not have any more. So they send a request to the website when `REVALIDATE_URL` is set, after the change is saved, and only write to the log otherwise.
- `cargohold port` creates a new app for the port. It does not copy the values of `.env`, because `cargohold dev` changes the tables of the database it finds there. The original's folder `src` is left out, so the code is in `src/app/collections` and not in `src/app/src/collections`.
- The tool reads the app's `.env` files, because a config often needs its variables to load. No value in them that is longer than five characters gets into the code, also when a computed text contains it.
- `nodemailerAdapter()` without a mail server becomes `console_email()`. In Payload it opens a test account at `ethereal.email` when the server starts.
- `r2Storage` reads its bucket from Cloudflare Workers. The port reads four variables instead and reaches the bucket over its S3 API.
- The test apps keep their hand-written storages in `helpers/shared/storage_emulators.rs`, because the originals load the addresses of the emulators from a file of the test suite.
- `sqliteAdapter` becomes `sqlite(…)` and `mongooseAdapter` becomes `mongodb(…)`. Hooks that get the connection of Mongoose and settings of its schemas are left to do by hand.
- Dates are read and changed in the time zone of the server, like in Node.
- `toLocaleString`, `Intl.NumberFormat` and `Intl.DateTimeFormat` are written again in `cargohold::js`, with a list of 460 KB that a script collects from Node. ICU4X, the library behind `icu_collator`, writes currencies only in an experimental crate and has no options for dates like those of JavaScript. A test compares with Node's answers, also the parts of `formatToParts`.
- A `Set`, `Intl.DateTimeFormat` or `Intl.NumberFormat` that goes into a `Map`, a list or an object is stored there as an object with a hidden key, such as `[[Set]]`, because these hold JSON. SQL is never stored that way, since data from a request could then pass for SQL. A function that returns SQL or a `Map` in an object, `{ where, having }`, returns a tuple in Rust instead.
- `localeCompare` and `Intl.Collator` sort with the same tables from Unicode as Node, from the crate `icu_collator`. Without a language they sort like English, whatever the language of the server is.
- The most used functions of `date-fns`, `lodash`, `slugify`, `nanoid`, `uuid` and `escape-html` are written again in `cargohold::js`, so an app that uses them needs no work there and gets no new dependency. `crates/js/tests/packages.mjs` asks the real packages, and a test compares the answers. Other packages stay by hand, because each one needs a decision.
- `zod` is written again there too, because many apps check their input with it, and no crate gives its messages. The tool reads the finished schemas in Node and not their source, so every way to put a schema together works.
- Settings that `zod` checks at the top of a file are checked when the port reads the first one, which is while it starts. Wrong ones end the program like in Node.
- Helpers of the app that throw when a variable is missing, and checks at the top of a file, run while the app starts and end it like in Node. A variable that is only read there counts as read.
- An app does not start as long as `secret`, `serverURL`, `cors`, `csrf` or a setting below `auth` could not be converted. A note alone is easy to miss, and without these settings the server would take logins from any website.
- A list is sorted in the same steps as in Node. Sorting in Rust's standard library can stop the program when a function of the app gives no real order, such as `() => Math.random() - 0.5`.
- A function of the app that others call becomes a Rust function in the file of its original when it has several steps or calls itself. A small one, or one that changes what it gets, is written out where it is called, because Rust passes a borrowed value. What it gets is computed before its first step, also when that step changes the list or object that the value comes from.
- A function that stands inside of another one and calls itself stays there, and gets the variables around it as parameters. If it calls itself and changes its own parameters, it is not converted.
- A function of the app that gives a `Response` becomes one that gives `Response` or `Option<Response>`. When the response is one of several properties, or takes the place of a value, the function gives an `Answer` with the two parts `value` and `response`, whatever the property was called. A Rust document cannot hold a response.
- Work that the original starts without waiting for it goes on in the background with `in_background`. An error in it is written to the log, because nobody else would see it.
- Functions that threads of other areas wrote by hand for their suites stay as they are, also where the tool could convert them now.
- `fetch` in `cargohold::js` is a small client on `hyper` and `rustls`, which the server uses anyway. It reads the whole answer at once, up to 64 MB, and does not ask for compressed answers.
- `cargohold::js` works on Rust's own types and does not wrap them. `args.req.user.prop("role").is("admin")` reads a missing user like `req.user?.role === 'admin'`. Where the original would throw because it reads a property of `undefined`, the port sees a missing value.
- The recorder does not write Rust tests. `cargohold-replay` reads the recordings in one test, so new recordings need no new code.
- A recording names a function by its place in the config, such as `collections.posts.access.read`. The port has the same places, so nothing has to be mapped by hand.
- Functions changed by hand survive the next run. `port.lock.json` holds a hash of each generated item, and the tool replaces only items that still have theirs. An item that was deleted stays away, unless its whole file was.
- The editor of a rich text field comes from the calls in the source, such as `LinkFeature({ fields })`, because the finished config only holds what they made of it. A function that chooses the features runs once with marks for the defaults, so the port adds to or takes away from the defaults like the original. A feature that the app made itself is left to do by hand.
- A migration is converted step by step, unlike a function, because its SQL has to stay in order. It fails at the first step that is not ported, and the transaction undoes the rest.
- A converted migration is never written again, because a migration that ran must not change.
- `components.json` never marks a component as safe for the browser. Someone has to read its code first.
- Nodemailer is replaced while a config is read, because it opens a mail account on the internet.
- The configs under `test/evals` are left out, because they test coding assistants. So is `test/benchmark-blocks`: it generates 600 block types in a loop for one memory measurement.
- `buildConfigWithDefaults` is ported by hand in `crates/testapps/src/defaults.rs`. It sets automatic login, the default editor, languages and the declaration of types.

## Read in Payload

- `test/*/config.ts`
- [`templates/website/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/website/src)
- [`templates/ecommerce/src`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/templates/ecommerce/src)
- [`packages/codemod`](https://github.com/payloadcms/payload/tree/c3bb921197a77055b2870b1f63206c935adb3893/packages/codemod)
