# cargohold-port

Converts a Payload 4 app to Rust. Node has to be installed on the machine that runs it, and the app's packages too.

```sh
cargohold port ../my-app my-new-app
```

This creates an app like `cargohold new` and writes one Rust file for each original file to `src/app`, with the same folders but without the original's `src`. Next to them are `port-report.md` with everything that is left to do, and `port.lock.json`, which belongs into version control. The config is found through `tsconfig.json` like in Payload, or named with `--config`. Run the command again after a change of the original: what you changed in Rust stays.

`.env` gets a new secret, the address of a new database, and the names of the app's other variables. When port 5432 is taken on the machine, that database gets the next free one. Their values are not copied, so that nobody changes the tables of the original database by accident. When the port is done, give it the original's `PAYLOAD_SECRET` and database: Cargohold uses the same tables, and passwords and API keys go on working.

To add an app to an existing program, use the tool behind it:

```sh
cargohold-port <folder> [<config>...] --out <folder> [--module crate::apps] [--panel <folder>] [--data <folder>]
```

The tool runs the config once in Node, with the app's `.env` files like Next.js in development. It neither opens the database nor sends anything.

An app on Payload 3 has to be on Payload 4 first, and the tool says so. `npx @payloadcms/codemod upgrade` changes most of its code. One of these changes matters for the port: since version 4 the Local API checks the access rules unless a call has `overrideAccess: true`, and Cargohold does the same.

## Functions

Access rules, conditions, hooks, validation, labels, URLs, filters and endpoints that only read their arguments become Rust by rules:

```ts
read: ({ req: { user } }) => {
  if (user?.roles?.includes('admin')) {
    return true
  }
  return { _status: { equals: 'published' } }
}
```

```rust
.read_access(|args: AccessArgs| {
    if args.req.user.prop("roles").includes("admin") {
        return Access::Allow;
    }
    Access::Where(field("_status").equals("published"))
})
```

`prop`, `includes` and the like come from [`cargohold::js`](../js/README.md), which keeps JavaScript's rules for missing values, truthiness and comparisons. A function of the app with several steps becomes a function in the Rust file of its original, and small ones are written out where they are called. Constants get their value. A list, an object, a `Map` or a `Set` at the top of a file becomes a function that gives it, such as `labels()`.

Hooks, endpoints, tasks and workflows that wait are converted too, with the Local API, loops, variables, `try` and `switch`:

```ts
async ({ data, req }) => {
  const { docs } = await req.payload.find({ collection: 'tenants', limit: 1, req })
  if (!data.tenant) {
    data.tenant = docs[0]?.id
  }
}
```

```rust
pub async fn posts_before_change(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let source = args
        .req
        .cms
        .find(Find::new("tenants").limit(1).req(&args.req))
        .await?;
    if !args.data.prop("tenant").is_truthy() {
        args.data
            .assign("tenant", source.docs.first().prop("id"));
    }
    Ok(Some(args.data))
}
```

Around that, most of what hooks and endpoints of real apps do has a counterpart:

| Original | Rust |
| --- | --- |
| `req.payload.sendEmail({ to, subject, html })` | `cms.send_email(EmailMessage::default()…)` |
| `fetch(url, { method: 'POST', headers, body })` | `fetch(Fetch::new(url)…)`, an HTTPS client without C |
| `initTransaction(req)`, `commitTransaction`, `killTransaction` | the same names in `cargohold::js` |
| `new URL(req.url).searchParams.get('page')` | `req.uri.query_param("page")` |
| `const link = new URL(path, site)`, `link.searchParams.set('token', token)` | `let mut link = Url::based(path, site)?`, `link.set_param("token", token)` |
| `throw new QuotaError(5)` with `class QuotaError extends APIError` | `return Err(Error::api("…", StatusCode::TOO_MANY_REQUESTS).with_name("QuotaError"))` |
| `error instanceof QuotaError` | `error.is("QuotaError")` |
| `errors.push({ path, message })`, `throw new ValidationError({ errors })` | `errors.append(…)`, `Err(Error::validation(…, field_errors(&errors)))` |
| `await Promise.allSettled(hooks.map(send))` | a list of `settled(run_async(async { … }).await)` |
| `req.file.name = 'new.jpg'`, `args.data.title = title` before an operation | `args.change_file(\|file\| file.name = "new.jpg".to_string())`, `args.args.data_mut().assign("title", title)` |
| `if ('docs' in result) …`, `return { ...result, isNew: true }` after an operation | `if args.result.has_docs() { … }`, `Some(args.result.with_doc(…))` |
| `const form = await req.formData()`, `payload.create({ …, file: { data, name, … } })` | `read_form(&req).await?`, `Create::new(…).file(File { … })` |
| `await req.payload.auth({ headers: req.headers })` | `req.cms.auth(None, Authenticate { headers, … }).await?` |
| `price.toLocaleString('de-CH', { style: 'currency', currency: 'CHF' })` | `NumberFormat::new("de-CH").currency("CHF").shown(price)`, equal to Node's for 470 languages and countries |
| `new Date(doc.date).toLocaleDateString('fr', { month: 'long', timeZone: 'Europe/Paris' })` | `DateFormat::new("fr").month("long").time_zone("Europe/Paris").format(…)` |
| `new Response(csv, { headers })`, `Response.redirect(url)` | `text_response(…).with_header(…)`, `empty_response(…)` |
| `const refused = guard(req); if (refused) return refused` | `let refused = guard(&req)?; if let Some(refused) = refused { return Ok(refused); }` |
| `if (!parsed.ok) return parsed.response` | `if !parsed.value.prop("ok").is_truthy() { return parsed.response.answered(); }` |
| `req.responseHeaders`, `generateCookie`, `parseCookies` | `add_response_headers`, `generate_cookie`, `cookie` |
| `createHmac('sha256', key).update(body).digest('hex')` | `hmac_sha256_hex(key, body)` |
| ``await req.payload.db.drizzle.execute(sql`SELECT … WHERE "id" = ${id}`)`` | `req.cms.drizzle().execute(sql(r#"SELECT … WHERE "id" = $1"#, [id])).await?`, [see below](#sql) |
| `catch (error) { if (error.cause?.code === '23505') … }`, `typeof error === 'object'` | `error.part("cause").prop("code").is("23505")`, `error.part(…)` reads what JavaScript sees on the error |
| `args.where = { and: [args.where, own] }`, `return { ...args, draft: false }` before an operation | `args.args.set_arg("where", …)?`, `args.args.with_arg("draft", false)?` |
| `{ ...req, user }`, `{ ...req, context: { ...req.context, quiet: true } }` as the request of another call | `request_copy(&req).with(\|parts\| parts.user = …)` |
| `const seen = new WeakSet()` at the top of a file, `seen.add(req)`, `seen.has(req)`, also a `WeakMap` | `req.marks.set("src/hooks/posts#seen", true)`, `req.marks.get(…)`, which lives as long as the request |
| `let current = error; while (…) current = current.cause`, `Sentry.captureException(error.cause ?? error)` | `error.error_value()`, the error as a value with its name, message, cause and own properties, `capture_value(&found, …)` |
| `payload.db.findGlobal({ slug, req })`, `payload.db.updateOne({ … })`, which skip hooks and access | `cms.db.find_global(&db_context(Some(&req)), FindGlobal::new(slug)).await?` |
| `await payload.kv.get('last')`, `if (!payload.db.tables[slug]) …` | `cms.kv.get("last").await?`, `table_exists(&cms, slug).await?` |
| `req.context[key]`, `` req.context[`count:${name}`] = 1 `` | `req.context.get(&key)`, `req.context.assign(&key, 1)` |
| `path.basename(file)`, `path.join('a', name)` of `node:path` | `basename(file, …)?`, `join_paths([…])?` |
| `Sentry.captureException(error, { tags, extra })`, `Sentry.addBreadcrumb({ message })` | `capture_exception(&error, …)`, `add_breadcrumb(…)`, which [the feature `sentry`](../../docs/monitoring.md) sends |
| `validate: text`, `text(value, options)` of `payload/shared`, also `number`, `email` and others that do not wait | `args.valid_text(value)` |
| `payload.find({ …, populate, joins, select })` | `Find::new(…).populate(…).joins(…).select(…)` |
| `new Set(tags)`, `new Map(rows.map((row) => [row.id, row]))` | `Set::new(…)`, `Map::new(…)`, which keep the order like JavaScript |
| `const names = groups.get(kind) ?? new Set()`, `names.add(name)`, `groups.set(kind, names)` | `let mut names = groups.get(kind).defined_or(Set::default().kept())`, `names.add_item(name)`, `groups.set(kind, &names)` |
| `const { having, where } = filtersOf(req.query)`, two pieces of SQL or a `Map` in one object | `let parts = filters_of(…)`, `let having = parts.0`, `let where_ = parts.1` |
| `new Intl.DateTimeFormat('en', { timeZone }).formatToParts(date)`, a format in a `Map` | `DateFormat::new("en").try_time_zone(time_zone)?.format_to_parts(date)?`, `KeptFormat::of(formats.get(time_zone))?` |
| `collect(child, path, found)`, a function that calls itself and fills the list `found` | `collect(child, path, &mut found)` |
| `const access = as === 'all' ? { overrideAccess: true } : { overrideAccess: false, user }`, then `payload.find({ collection, ...access })` | `let access_override_access = …`, `let access_user = …`, then `.override_access(…).user(…)` |
| `payload.config.localization`, `payload.config.blocks`, `await getAccessResults({ req })` | `listed_localization(&cms.config)`, `listed_blocks(&cms.config)`, `access_results(&req).await?` |
| `const { password, ...rest } = user` | `without(&user, &["password"])` |
| `due.setDate(due.getDate() + 14)` | `due = set_date(due, [get_date(due) + 14.0])` |
| `sendMail(doc).catch(log)` or `setTimeout(work, 0)` without `await` | `in_background(async move { … })` |
| `clearTimeout(timer)`, `timer = setTimeout(save, 500)`, `setInterval(check, 60_000)` | `clear_timer(&*timer)`, `set_timeout(500, async move { … })`, `set_interval(60000, move \|\| { … })` |
| `data.items.forEach((item, index) => { item.order = index })` | `for (item, index) in objects_mut(data.place_at(&["items"])).zip(0i64..)` |
| `data.items.splice(at, 1)`, `queue.shift()`, `delete data.draft` | `data.splice_at(&["items"], at, 1, …)`, `queue.take_first()`, `data.assign("draft", None::<Value>)` |
| `const textOf = (node) => node.children.map(textOf).join('')` | `fn text_of(node: Option<&Value>) -> Option<Value>` |
| `const nameOf = async (id, day: Date, req): Promise<string> => { … }`, `await nameOf(data.page, new Date(), req)` | `async fn name_of(id: Option<&Value>, day: f64, req: &Req) -> Result<String>`, `name_of(args.data.prop("page"), now_ms(), &args.req).await?` |
| `rows: while (…) { continue rows }`, `for (let at = 0; at < 10; at += 2)` | `'rows: while … { continue 'rows; }`, `for at in (0..10).step_by(2)` |
| `for (…) { try { if (!item.term) continue; … } catch (error) { … } }` | the steps of `try` answer with `Ok(true)` for `continue`, and the loop goes on |
| `try { … } finally { await unlock() }` | the last steps run after an error or a `return` too, then it goes on |
| `const byRank = groupBy(users, (user) => user.rank)`, with a `groupBy` of the app | `list::group_by(users, \|user\| user.prop("rank").cloned())` |
| `await retry(() => check(order), 3)`, with a `retry` of the app | `retry(\|\| Box::pin(async move { … }), Some(&Value::from(3))).await?` |
| `const { errors } = result`, then `errors.push(problem)` | `result.append_at(&["errors"], problem)`, because both are the same list |
| `COLUMNS.map(({ key, format }) => (format ? format(row[key]) : row[key]))` | `json!([row.prop("name").cloned(), …])`, one entry for each column of the list |
| `class RateLimiter { … }`, `limiter.allow(ip)`, `import * as mails from './mails'` | the functions of its methods and of the module |
| `await payload.jobs.queue({ task: 'remind', input })`, `await payload.jobs.run({ queue: 'daily' })` | `cms.queue(QueueJob::new()…).await?`, `cms.run(RunJobs::new()…).await?` |
| `createAuthToken({ … })`, `getFieldsToSign`, `jwtSign`, `extractJWT` for a login of the app's own | `create_auth_token`, `fields_to_sign`, `jwt_sign`, `extract_jwt` |
| `const hash = createHash('sha256')`, `for (…) hash.update(part)`, `hash.digest('hex')` | `let mut hash = Hash::sha256()`, `hash.add(part)`, `text_of(&hash.digest(), "hex")` |
| `BigInt(id) * 3n`, `digest.readBigInt64BE(0)`, `BigInt.asIntN(64, key)` | `big_multiply(big_int(id)?, 3)?`, `read_big_int64_be(&digest, 0.0)?`, `as_int_n(64, key)?`, with an `i128` |
| `Promise.race([find(), new Promise((_, reject) => setTimeout(() => reject(new Error('late')), 500))])` | `within(500, async move { … }).await?.ok_or_else(\|\| Error::internal("late"))?` |
| `fetch(url, { signal: AbortSignal.timeout(5000) })`, `new AbortController()` | `Fetch::new(url).timeout(5000)`, `Aborter::new()` |
| `await readFile(file, 'utf8')`, `fs.existsSync(file)`, `fs.mkdirSync(folder, { recursive: true })` | `text_of(&fs::read_file(&file).await?, "utf8")`, `fs::exists_sync(&file)`, `fs::mkdir_sync(&folder, true)?` |
| `path.resolve(dirname, '../data', name)`, `path.relative(folder, file)` | `resolved_path([app_path("data").string(), name.string()])?`, `relative_path(&folder, &file)?` |
| `error.status = 404`, `new Error('…', { cause })`, `JSON.stringify(error)` | `error.set_part("status", 404)`, `.with_parts(…)`, `stringify(error.error_json())` |
| `const start = data.start ? new Date(data.start) : null`, `start && start < end` | an `Option<f64>` with the milliseconds, `start.is_some() && …` |
| `HANDLERS[data.kind]?.(data)` with an object of functions | a `match` with one branch for each name |
| `value.constructor === Object`, `error.constructor.name` | `value.constructor_name().is("Object")`, `error.class_name()` |
| `for (const [key, group] of Object.entries(groups)) group.key = key` | `for (key, group) in entries_mut(&mut groups) { group.assign("key", key); }` |
| `req.payload.config.collections`, `req.payload.collections[slug].config` | `listed_collections(&req.cms.config)`, `req.cms.config.collection(&slug)` |
| `const store = client(payload)`, `store.find({ … })`, with a `client` that gives an object of functions | `Find::new("posts")…`, with the options that `client` adds |
| `let last`, changed in a loop or a `catch` and thrown at the end | `let mut last: Option<Error> = None`, `Err(last.unwrap_or_else(…))` |
| `ids.sort((a, b) => (BigInt(a) < BigInt(b) ? -1 : 1))` | `ids.try_sorted(\|a, b\| …)?`, because `BigInt` can fail |
| `new URL(req.url).pathname`, `url.searchParams.delete('page')` | `request_url(&req)?`, `url.delete_param("page")` |
| `payload.db.pool.query('SELECT … WHERE "id" = $1', [id])` | `req.cms.drizzle().query("SELECT … WHERE \"id\" = $1", [id]).await?` |
| `Buffer.concat([iv, sealed])`, `bytes[0]`, `bytes.subarray(0, 16)`, `Math.imul(hash, 31)` | `join_bytes([iv, sealed])`, `byte_at(&bytes, 0)`, `byte_part(&bytes, 0, 16)`, `imul(hash, 31.0)` |
| `const send = makeSender('shop')` at the top of a file, with a function that gives a function | a function `send` with the values it was made with |
| `void (async () => { … })()`, `const kind = (() => { … })()` | `in_background(async move { … })`, `let kind = run(\|\| { … })` |

A variable, an object, a `Map` or a `Set` that changes while the app runs, such as the counters of a rate limit or a small cache, is kept in memory in Rust too:

```ts
const attempts = new Map<string, number>()

export const checkLimit = async ({ data, req }) => {
  attempts.set(data.email, (attempts.get(data.email) ?? 0) + 1)
  if (attempts.get(data.email) > 5) {
    await report(data.email, req)
    throw new APIError('Too many attempts', 429)
  }
  return data
}
```

```rust
pub fn lock_attempts() -> Held<Map> {
    static ATTEMPTS: Shared<Map> = Shared::new(Map::default);
    ATTEMPTS.lock()
}

pub async fn check_limit(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut attempts = lock_attempts();
    …
    if attempts.get(args.data.prop("email")).to_number() > 5.0 {
        drop(attempts);
        report(args.data.prop("email"), &args.req).await?;
        …
```

A `setInterval` at the top of a file, such as one that removes old entries, starts with the app: `config.after_init(every(60000, limit::timer))`.

A variable that a given function changes, such as a counter in the callback of a helper, stands behind the same kind of lock when the helper waits:

```ts
let total = 0
await eachPage(req, async (docs) => {
  total += docs.length
})
return Response.json({ total })
```

```rust
let total_lock: Common<Option<Value>> = Common::new(Some(json!(0)));
each_page(&req, |docs| {
    let total_lock = &total_lock;
    Box::pin(async move {
        let mut total = total_lock.lock();
        *total = Some(add(&*total, docs.length()));
        Ok(None)
    })
})
.await?;
```

Other requests wait while a function holds a value of the whole app. In JavaScript they also run only while a function waits for something, so the port gives the value back before each `.await` and takes it again after.

[`example`](example/src), [`store`](store/src), [`booking`](booking/src) and [`club`](club/src) are small apps with such functions. Their ports are part of the test apps, such as [the one of `booking`](../testapps/src/apps/port_booking).

A field hook that changes other fields of the document answers with `FieldHookOutput::default().set("siblingField", …)`, and a hook before or after an operation that changes nothing becomes `Ok(None)`.

Rust copies a value where JavaScript shares it. So a function stays a stub when the copy and the original would differ. The report calls it:

- "changes a value that is also kept elsewhere": `const own = { ...data }`, then `own.meta.size = 1`, and `data.meta` is read later. The same goes for an item of `new Map(items.map((item) => [item.id, item]))`, a list after `filter`, a helper that gives back a part of what it got, and a helper that returns `{ list, main: list.filter(…) }`, when the items of `list` change later.
- "reads `best` after it changed": `let best = items[0]`, then a loop that sets `sum` on every item, and `best.sum` is read later.
- "compares two copies of an object": `const last = items.at(-1)`, then `item === last`. `item.id === last.id` is converted.

A variable that is put back is fine: `let list = data.list ?? []`, `list = list.filter(…)`, `list.push(…)`, `data.list = list`.

A list, an object or a variable cannot hold `NaN` or `Infinity`, only `null`. The tool follows where a number comes from: after `const [hour] = time.split(':').map(Number)`, `isNaN(hour)` becomes `hour.kept_number().to_number().is_nan()`, which reads the `null` as `NaN`. `let lowest = Infinity` with `if (price < lowest) lowest = price` starts as a missing value that counts as `f64::INFINITY`. These leave a stub:

- `Infinity` in an object, a list or a setting, `{ min: Infinity }`
- a test of a value that can be both `NaN` and `null`, `const size = text ? Number(text) : null`, then `isNaN(size)`
- `sizes.includes(NaN)`

An `undefined` inside of a list becomes `null` too. `[title, subtitle].filter((text) => text !== undefined)` and `items.map(noteOf).filter(isDefined)` leave such items out before that, and `Object.fromEntries(items.map((item) => [item.id, item.note]))` leaves out the property. Other code that asks for the difference stays a stub, because it "tells `undefined` from `null` in a list": `const notes = items.map((item) => item.note)`, then `notes[0] === undefined`, or `const [name, note = 'none'] = pair`. `notes[0] == null`, `notes[0] ?? 'none'` and `notes.filter(Boolean)` are converted.

A function that calls a package without a counterpart, or that waits in the middle of a statement that uses a value kept in memory, stays a stub too.

These stay by hand too:

- errors that are kept in a list or an object, `AggregateError`, and `error.errno`
- formats in an object at the top of a file, `const FORMATS = { day: new Intl.DateTimeFormat('de') }`
- a `WeakMap` or `WeakSet` whose keys are not requests
- the forms of `fs` with a callback, streams, and a `Buffer` that is kept in memory, a list or an object
- `BigInt` with more than 128 bits, which ends with a `RangeError` in Rust, and lists of `BigInt`s
- a list that gets shorter while a loop goes over it
- an object of functions that uses `this`, or that is given to another function
- `JSON.stringify` with a function as its second argument
- `Promise.race` with something else than one call and one time limit

### SQL

Queries with `sql` of Drizzle keep their text, with the values as parameters. `sql.join`, `sql.raw`, `sql.identifier` and a piece of SQL inside of another one work too, and so does a list, as in `IN ${ids}`:

```ts
const db = req.payload.db.sessions?.[await req.transactionID]?.db ?? req.payload.db.drizzle
const { rows } = await db.execute(sql`
  UPDATE "goods" SET "stock" = "stock" - ${data.count} WHERE "id" = ${data.id} RETURNING "stock"`)
```

```rust
let db = args
    .req
    .cms
    .drizzle_session(args.req.transaction.as_ref())
    .unwrap_or_else(|| args.req.cms.drizzle());
let source = db
    .execute(sql(
        r#"
  UPDATE "goods" SET "stock" = "stock" - $1 WHERE "id" = $2 RETURNING "stock""#,
        [
            args.data.prop("count").cloned(),
            args.data.prop("id").cloned(),
        ],
    ))
    .await?;
```

A query in the session of a request belongs to its transaction. The rows have the types that the original gets, such as a text for a `numeric` and for a count. An error has the same message, and its `cause` the database's `code`, `constraint`, `detail` and `table`. A piece of SQL at the top of a file, also one that a helper makes, such as `const isFixed = isOneOf(['a', 'b'])`, becomes a function that gives it. If the helper can throw or uses what the tool cannot convert, the function gives the finished text, `sql("'shirt', 'ball'", [])`. Queries that Drizzle builds from tables, such as `db.select().from(posts)`, stay by hand.

### Transactions

A helper that opens its own transaction, takes locks and calls a function of its caller is converted with all of its callers:

```ts
export const withLock = async <T>(payload: Payload, key: bigint, work: (req: PayloadRequest) => Promise<T>) => {
  const id = await payload.db.beginTransaction()
  const db = payload.db.sessions[id].db
  try {
    await db.execute(sql`SELECT pg_advisory_xact_lock(${key.toString()})`)
    const result = await work({ payload, transactionID: id } as PayloadRequest)
    await payload.db.commitTransaction(id)
    return result
  } catch (error) {
    await payload.db.rollbackTransaction(id)
    throw error
  }
}
```

```rust
let id = cms.db.begin_transaction().await?;
let db = cms.drizzle_session(id.as_ref());
match run_async(async {
    db.clone()
        .connected()?
        .execute(sql(
            "SELECT pg_advisory_xact_lock($1)",
            [Some(Value::from(key.to_string()))],
        ))
        .await?;
    let result = work(request_in(cms, id.as_ref())).await?;
    commit_if_open(cms, id.as_ref()).await?;
    Ok(result)
}).await {
    Ok(value) => Ok(value),
    Err(error) => {
        roll_back_if_open(cms, id.as_ref()).await?;
        Err(error)
    }
}
```

Committing a transaction that is saved already does nothing, as in Payload. One that was lost in between, such as by a statement that the database refused, is an error, where Payload answers with success.

Work that waits until the transaction of a request has ended goes on in the background, and reads the state of the transaction each time:

```ts
export function afterTransaction(req: PayloadRequest, work: () => void) {
  const started = Date.now()
  const look = () => {
    if (req.transactionID && Date.now() - started < 30_000) {
      setTimeout(look, 25).unref?.()
      return
    }
    work()
  }
  setTimeout(look, 25).unref?.()
}
```

```rust
pub fn after_transaction(req: &Req, work: impl Future<Output = Result<()>> + Send + 'static) {
    let started = now_ms();
    {
        let req = req.clone();
        in_background(async move {
            sleep(25).await;
            loop {
                if open_transaction(&req).is_some() && (now_ms() - started) < 30000.0 {
                    sleep(25).await;
                    continue;
                }
                work.await?;
                break;
            }
            Ok(())
        });
    }
}
```

Payload removes `transactionID` from the request when it commits or rolls back. A copy of a request in Rust keeps it, so `open_transaction` asks whether the transaction is still open.

### Files of the app

A path that starts at `import.meta.url`, `__dirname` or `process.cwd()` starts at the folder of the Rust app, without the original's `src`: `src/data/prices.csv` becomes `app_path("data/prices.csv")`, and `public/icon.png` stays where it is. The report lists the files that the functions use, so that you can copy them.

## Settings from the environment

Settings that depend on `process.env` still do after the port, also through constants and functions of the app:

```ts
cors: [getServerSideURL(), process.env.SHOP_URL || ''].filter(Boolean),
debug: process.env.NODE_ENV !== 'production',
collections: [Users, ...(process.env.WITH_NOTES ? [Notes] : [])],
```

```rust
.cors(Cors { origins: Origins::List([get_url::get_server_side_url().string(), …]…), … })
.debug(node_env() != "production")
.collection(users::users())
.when(env::var("WITH_NOTES").ok().is_truthy(), |config| config.collection(notes::notes()))
```

The tool reads both sides of a choice such as `test ? a : b` or `...(test && { … })` in a config, so it writes the same Rust whatever is set on the machine that runs it. No value of a variable ends up in the code. A setting that it cannot convert keeps the value from the port when that holds nothing of the environment, and is left out otherwise. A text that stands in the app's own files is no such value, even when a variable holds a word of it, such as the name of the shop. When a setting gets exactly that word in a way that the tool cannot follow, it keeps it, and the report says that it may depend on the variable. The report lists both, every `if` or `switch` that a variable decided while the config was read, and the variables that the app reads but the Rust code does not.

An app that stops when a variable is missing still does, whether a helper throws or a check at the top of a file ends the process:

```ts
const secret = requireEnv('PAYLOAD_SECRET')
if (!process.env.MAIL_KEY) throw new Error('MAIL_KEY is not set')
```

```rust
environment::check_settings().or_exit();
config.when_some(environment::require_env(…).or_exit().string(), |config, value| config.secret(value))
```

`check_settings()` holds the checks of a file in their order, `config()` runs them first, and `.or_exit()` writes the error to the terminal and ends with status 1.

An app must not start with less protection than before, so the port ends the config with `.not_ported(["csrf, src/payload.config.ts:12"])` when it could not convert `secret`, `serverURL`, `cors`, `csrf` or a setting below `auth` of a collection. That line stops the start and names these settings. Write them in Rust and remove it.

`next dev` and `next start` set `NODE_ENV` themselves. `node_env()` does the same: `production` in a release build, `development` in a debug build, unless the variable is set.

## npm packages

Calls of these packages are converted to `cargohold::js`, which answers like the originals:

| Package | Converted |
| --- | --- |
| `date-fns` | `format` and `startOfWeek` with every language of the package, `formatISO`, `parseISO`, `add…`, `sub…`, `differenceIn…`, `startOf…`, `endOf…`, `is…`, `set…`, `get…`, `max`, `min` and `compareAsc` |
| `lodash`, `lodash-es`, `lodash.get` and so on | `get`, `isEqual`, `isEmpty`, `pick`, `omit`, `cloneDeep`, `compact`, `chunk`, `uniq`, `uniqBy`, `groupBy`, `keyBy`, `sumBy`, `sortBy`, `orderBy`, `truncate`, `words`, the ones that change the case, and checks of a type |
| `slugify` | with all options and languages, but not `slugify.extend` |
| `nanoid`, `uuid`, `escape-html` | `nanoid()`, `v4()`, `escapeHtml()` |
| `zod` 4, and `z` of `payload` | schemas, their checks and all forms of their errors, [see below](#zod) |

```ts
const until = addDays(parseISO(data.start), 14)
data.label = `until ${format(until, 'd. MMMM yyyy', { locale: de })}`
data.slug = slugify(data.title, { lower: true, strict: true })
```

```rust
let until = date_fns::add_days(date_fns::parse_iso(args.data.prop("start")), 14.0);
args.data.assign("label", format!("until {}", date_fns::format_in(until, "d. MMMM yyyy", "de")?));
let value = Slug::new().lower().strict().of(args.data.prop("title"))?;
args.data.assign("slug", value);
```

A call of another package, or with a function or option that is not in the list, leaves a stub that names it.

### zod

A schema stays a schema in Rust, with the same messages, the same order of the issues and the same types as in `zod` 4.6:

```ts
export const requestSchema = z.object({
  email: z.string().email('Please enter a valid email'),
  message: z.string().trim().min(10).max(1000),
  topic: z.enum(['rooms', 'prices', 'other']).default('other'),
})

const parsed = requestSchema.safeParse(await req.json())
if (!parsed.success) {
  return Response.json({ errors: parsed.error.flatten().fieldErrors }, { status: 400 })
}
```

```rust
pub fn request_schema() -> &'static Schema {
    static REQUEST_SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("email", zod::string().email().message("Please enter a valid email")),
            ("message", zod::string().trim().min(10).max(1000)),
            ("topic", zod::one_of(["rooms", "prices", "other"]).default("other")),
        ])
    });
    &REQUEST_SCHEMA
}

let parsed = schemas::request_schema().safe_parse(read_json(&req).await?);
if !parsed.success {
    return json_response(
        StatusCode::BAD_REQUEST,
        &Document::new().with("errors", parsed.error.flatten_error().prop("fieldErrors")),
    );
}
```

The tool reads the finished schemas, so `extend`, `pick`, `partial`, a schema from a helper and the like need no counterpart. The functions in `refine`, `superRefine`, `transform` and `preprocess` are converted like others, and so are schemas that hold themselves. `error instanceof ZodError`, `issues`, `flatten`, `format`, `z.treeifyError` and `z.prettifyError` work too.

Settings that `zod` checks when the app starts, `export const env = schema.parse(process.env)`, become `schema().parse_or_exit(environment())`. The port checks them when it reads the first one, writes the issues to the terminal and ends with status 1.

These leave a stub:

- functions that wait, such as `refine(async …)`, and messages that a function makes
- schemas that are put together inside of a function
- `base64`, `jwt`, `ipv6`, credit card numbers and other formats that `zod` checks with code instead of a pattern
- codecs, a `transform` that makes a date, and dates in a schema that holds itself
- `zod` 3 and `createEnv` of `@t3-oss/env`

In a parsed value, `NaN` and an `undefined` inside of a list become `null`, because a document cannot hold them. An intersection whose two sides give different values has an issue, where `zod` throws an error.

## Plugins

A plugin changes the config. The tool runs the app's own plugins while it reads the config, so their fields, hooks and endpoints are part of the Rust config like everything else, and the plugin itself is gone. The report names each plugin that ran.

A plugin of the app that stands after an official one also sees the collections which that one adds. What it changes in them becomes a small plugin of its own:

```ts
plugins: [redirectsPlugin({ collections: ['pages'] }), addAuthorFields]
```

```rust
.plugin(redirects_plugin(RedirectsOptions::new().collections(["pages"])))
.plugin(Plugin::new(add_author_fields))

fn add_author_fields(mut config: Config) -> Config {
    change_collection(&mut config, "redirects", |collection| {
        collection.field(relationship("createdBy", "users"))
    });
    config
}
```

It does not see what an official plugin changes in the app's own collections, such as the fields of `plugin-seo`. The report names each plugin to check for that.

Payload's official plugins do not run in the config, because Cargohold has its own version of them. The tool converts the options of all eleven, with the functions in them, such as webhooks of Stripe, tools for MCP and hooks for exports. The client that `plugin-sentry` gets is left out, set `SENTRY_DSN` instead.

```ts
redirectsPlugin({
  collections: ['pages'],
  overrides: {
    fields: ({ defaultFields }) =>
      defaultFields.map((field) =>
        field.name === 'from' ? { ...field, admin: { description: 'The old address' } } : field,
      ),
    hooks: { afterChange: [rebuild] },
  },
}),
seoPlugin({ generateTitle: ({ doc }) => `${doc.title} | Shop` }),
```

```rust
.plugin(redirects_plugin(
    RedirectsOptions::new()
        .collections(["pages"])
        .overrides(redirects_overrides),
))
.plugin(seo_plugin(SeoOptions::new().generate_title(|args| {
    format!("{} | Shop", args.doc.prop("title").to_text())
})))

pub fn redirects_overrides(mut collection: Collection) -> Collection {
    change_field(&mut collection.fields, "from", |field: FieldBuilder<TextField>| {
        field.admin(FieldAdmin::new().description("The old address"))
    });
    collection.after_change(rebuild)
}
```

A function that changes the plugin's own fields is run once by the tool with these fields. So the Rust code holds what it changed, not the loop over all of them.

## Database

| Payload | Cargohold |
| --- | --- |
| `postgresAdapter`, `vercelPostgresAdapter` | `postgres(…)` |
| `sqliteAdapter` | `sqlite(…)` |
| `mongooseAdapter` | `mongodb(…)` |

Their options are methods, such as `.push(false)` or `.auto_pluralization(false)`, and the migrations come along. `connectOptions` of MongoDB become `client_options(|options| …)`. `cargohold port` puts the matching database into `docker-compose.yml` and an address for it into `.env`.

## Files

`s3Storage`, `gcsStorage`, `azureStorage`, `vercelBlobStorage` and `r2Storage` become the ones in `cargohold::storage`, with their collections, `generateFileURL`, `clientUploads` and `signedDownloads`:

```ts
storage: process.env.S3_BUCKET
  ? [
      s3Storage({
        bucket: process.env.S3_BUCKET,
        collections: { media: { prefix: 'media' } },
        config: { region: process.env.S3_REGION || 'eu-central-1' },
      }),
    ]
  : [],
```

```rust
.when(env::var("S3_BUCKET").ok().is_truthy(), |config| {
    config.storage([S3Storage::new(env::var("S3_BUCKET").unwrap_or_default())
        .collection("media", CloudCollection::new().prefix("media"))
        .config(s3::S3Config::new().region(
            env::var("S3_REGION").ok().truthy_or("eu-central-1").to_text(),
        ))])
})
```

`r2Storage` gets its bucket from Cloudflare Workers, where Cargohold does not run. The port reaches it over the network with `R2_BUCKET`, `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY`, and the report says so. A storage that the app wrote itself is left to do.

## Rich text

`lexicalEditor` with its features becomes `lexical()` from `cargohold::richtext`:

```ts
editor: lexicalEditor({
  features: ({ rootFeatures }) => [
    ...rootFeatures,
    HeadingFeature({ enabledHeadingSizes: ['h2', 'h3'] }),
    BlocksFeature({ blocks: [Banner] }),
  ],
})
```

```rust
.editor(lexical().features_with(|args| {
    let mut features = args.root_features;
    features.extend([
        heading_feature().enabled_heading_sizes(["h2", "h3"]).into(),
        blocks_feature().block(config::banner()).into(),
    ]);
    features
}))
```

`lexicalHTMLField({ htmlFieldName: 'html', lexicalFieldName: 'content' })` becomes `html_field("html", "content")`, and `CodeBlock()` becomes a block with `code_converter()`.

Features that the app made with `createServerFeature`, its own `converters` and the `jsx` of its blocks have to be written by hand, the report names them.

## Images and uploads

`sharpTransformer({ … })` with its collections, image sizes and limits becomes `sharp_transformer()`, which Cargohold computes without the sharp library:

```rust
.upload(UploadConfig::new().transformers([sharp_transformer().collection(
    "media",
    SharpCollection::new().focal_point(true).variants([
        ImageSize::new("thumbnail").width(300),
        ImageSize::new("og").width(1200).height(630).crop("center"),
    ]),
)]))
```

A transformer that the app made itself becomes an `UploadTransformer`. Simple rules in `canTransform` are converted, the functions that work on files are stubs.

## Email and key-value store

```ts
email: nodemailerAdapter({
  defaultFromAddress: 'shop@example.com',
  defaultFromName: 'Shop',
  transportOptions: {
    auth: { pass: process.env.SMTP_PASSWORD, user: process.env.SMTP_USER },
    host: process.env.SMTP_HOST,
    port: Number(process.env.SMTP_PORT),
  },
}),
kv: redisKVAdapter({ keyPrefix: 'shop:' }),
```

```rust
.email(
    smtp_email("shop@example.com", "Shop")
        .credentials(
            env::var("SMTP_USER").unwrap_or_default(),
            env::var("SMTP_PASSWORD").unwrap_or_default(),
        )
        .when_some(env::var("SMTP_HOST").ok(), |options, value| options.host(value))
        .port(env::var("SMTP_PORT").ok().to_number() as u16),
)
.kv(redis_kv().key_prefix("shop:"))
```

`nodemailer.createTransport` with options, with the name of a common mail service or with an address such as `smtp://user:password@host` works too, and so does `resendAdapter`. `nodemailerAdapter()` without a mail server opens a test account on the internet in Payload. Here it becomes `console_email()`, which writes to the log. Other transports need an adapter of your own.

## A website with Next.js

The website keeps its pages in a cache and has to learn which ones changed. Hooks that call `revalidatePath` or `revalidateTag` still do:

```rust
revalidate_path(&args.req, &path);
revalidate_tag_as(&args.req, "pages-sitemap", "max");
```

With `REVALIDATE_URL` set, each call sends `POST` with `{"path": "/about"}` or `{"tag": "pages-sitemap", "profile": "max"}` to that address, and `REVALIDATE_SECRET` as `authorization: Bearer …`. It does so once the change is saved, and not at all when it is undone. The save waits for the answer, at most five seconds, so the page is new when an editor opens it. If the website does not answer, the log says so and the document is saved all the same. Without the variable, the calls only write to the log. The website needs a route that calls the functions of `next/cache`:

```ts
import { revalidatePath, revalidateTag } from 'next/cache'

export const POST = async (request: Request) => {
  const secret = process.env.REVALIDATE_SECRET
  if (!secret || request.headers.get('authorization') !== `Bearer ${secret}`) {
    return new Response(null, { status: 401 })
  }
  const { path, profile, tag, type } = await request.json()
  if (path) {
    revalidatePath(path, type)
  } else {
    revalidateTag(tag, profile ?? 'max')
  }
  return new Response()
}
```

`cargohold generate:types` writes the TypeScript types for the website. The report says where the original had them, and `TypescriptConfig::output_file` can point there.

## After the first run

Look for `Not ported yet` in the code, or go through the report. A function that was not converted looks like this:

```rust
// Not ported yet: src/hooks/setPrefix.ts:4
//
// ({ data }) => {
//   data.prefix = shortHash.unique(data.title)
//   return data
// }
fn set_prefix(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("src/hooks/setPrefix.ts:4"))
}
```

The report names everything that stopped a function, not only the first thing:

```md
- `set_prefix` needs to be written by hand for 2 reasons, `src/hooks/setPrefix.ts:4`
  - uses `shortHash`, `src/hooks/setPrefix.ts:5`
  - calls `data.title.anchor`, `src/hooks/setPrefix.ts:6`
```

A table above that counts for each reason how many functions have it, and how many have nothing else. So it is clear which one is worth to be solved first. The tool cannot judge what a function does with a value that it could not read, so a reason may only show up once another one is gone. The work for one function is limited, so that the tool always finishes. A function that reaches the limit has the reason "takes too many steps to convert, so reasons can be missing".

Write the body, name the argument and remove the comment. Keep the name of the function. The tool can run again at any time: it leaves every function alone that differs from what it wrote, and updates the others. A function that you deleted stays away.

## Database and migrations

`db: postgresAdapter({ … })` becomes `.db(postgres(env::var("DATABASE_URL")…))` with the options of the adapter, including read replicas, extensions and `postgresUnaccent()`. `sqliteAdapter` becomes `sqlite(…)` with its options, for a file on the server. Hooks that change the tables (`beforeSchemaInit`, `afterSchemaInit`) and own operator handlers are written with Drizzle, so they stay in the report. Other databases do too.

The migrations of the app come along, one Rust file for each, with their snapshots and the list that Cargohold runs. The SQL is copied as it is:

```rust
pub async fn up(req: Req) -> Result<()> {
    req.execute_script(
        r#"
CREATE TABLE "posts" (…);
"#,
    )
    .await
}
```

The migrations that Payload wrote for a new version call the same step of Cargohold:

| Payload | Cargohold: `req.predefined_migration(…)` |
| --- | --- |
| `migrateSQLRowIDs({ db, plan })` | `PredefinedMigration::RowIds { plan }` |
| `migrateSizesToVariants({ db, payload })`, with `direction: 'down'` | `SizesToVariants`, `VariantsToSizes` |
| `migrateLocalizeStatus(…)`, `migratePostgresLocalizeStatus(…)` | `LocalizeStatus`, once for the whole app |
| `getBlocksToJsonMigrator(payload)` and its steps | `BlocksAsJson { before, after }`, without a temporary folder |
| `migratePostgresV2toV3(…)` | Nothing. Run it with Payload first if the database still has the tables of Payload 2 |

Every other step of a migration stands there as a comment, and the migration fails at that place until you write it. A migration that exists already is never written again. To get a new version, delete its file.

## Components of the admin panel

Payload's admin panel stays in React, so the app's own components stay TypeScript. The tool collects their names from the config and from `importMap.js`, and writes `components.json` for [the build of the panel](../../packages/panel/README.md):

```json
{
  "@/components/BeforeLogin#default": "../../my-app/src/components/BeforeLogin/index.tsx#default"
}
```

Entries that are there already are never changed. Components of packages keep the package's name, so install those packages with Bun next to `components.json`.

In Payload, a component without `'use client'` runs on the server. Here it runs in the browser. With `--panel packages/panel` the report lists each of these with its files and with what looks like it belongs to the server, such as environment variables. It also names components with `serverProps`, which Cargohold does not send.

## Packages

The report has the packages that the app's server code uses and what to do about each: what Cargohold has itself, what belongs to the browser, and what needs a crate or code of your own. It also names the patches in the app's folder `patches`, because nothing of them is ported.

## Check the functions

[`@cargohold/recorder`](../../packages/recorder/README.md) saves what the functions of the original app get and answer, [`cargohold-replay`](../replay/README.md) calls the ports with the same arguments and compares. This finds mistakes in functions that were written by hand, too.

## Compare a whole app

`crates/port/check.sh` converts one of the small apps, builds it, and starts the original in Node and the port next to each other, each with an empty database. The app's `check.ts` sends both the same requests and compares every answer, with its status and headers, and the emails that they would send:

```sh
crates/port/check.sh booking                              # SQLite, 188 comparisons
crates/port/check.sh store                                # MongoDB, 117 comparisons, needs Docker
crates/port/check.sh club postgres://user:password@host   # Postgres, 206 comparisons
```

All are the same. With `SHOW=1` it prints what it compares, and `KEEP=<folder>` keeps the logs when something differs.

## Payload's test configs

`crates/port/testapps.sh` converts the configs in `testapps.txt`, the small apps, the samples and four of Payload's templates to `crates/testapps/src/apps`, builds them and compares the settings of each app with the original. It needs Payload in `compat/.payload`, see [compat/README.md](../../compat/README.md). Known differences are listed in `compare.py` with a reason, any other fails the script. [`settings`](settings/src) depends on environment variables in many ways. The script converts it a second time with other values, which has to give the same Rust, and compares its settings with the original under both.

[`samples`](samples/src) holds 475 small functions, each with another way to write something in JavaScript. A test runs their ports with [the answers that the originals gave](samples/answers.jsonl), so a change in the rules or in `cargohold::js` cannot alter an answer without being noticed. `crates/port/testapps.sh` asks the originals again, with Node.

To check the functions of the test configs, record Payload's own test suites and replay them. This takes about ten minutes, or name single suites. It needs the services of the test harness.

```sh
bun crates/port/record.ts [<suite>...]
cargo run -p cargohold-testapps -- --replay target/recordings [<app>]
```

## How the code is put together

| Module | Does |
| --- | --- |
| `project`, `instrument` | Parse the source with oxc and mark each object, array and function with its place |
| `graph`, `reader/read.mjs` | Run the configs once in Node and read the finished objects with their marks |
| `shapes` | Tables of Payload's options: which setter each one becomes and how its value is written |
| `emit`, `closure`, `module` | Write the Rust code: one module for each file, names, imports, stubs, and the editors of rich text fields |
| `migrations`, `packages`, `components` | Convert migrations, list the packages and the admin components of an app |
| `tool` | Runs all steps, for `cargohold port` and `cargohold-port` |
| `translate` | Convert functions. `members` lists what each kind of argument offers |
| `merge`, `output`, `rust` | Format, keep what was changed by hand, write files, report and lock file |
