# cargohold-js

JavaScript's rules for values, for functions that were ported from TypeScript. Apps reach it as `cargohold::js`.

A value is `undefined`, `null` or something else. In Rust that is an `Option<&Value>` or `Option<Value>`: `None` is `undefined`, `Value::Null` is `null`.

| TypeScript | Rust |
| --- | --- |
| `user?.roles?.[0]` | `user.prop("roles").prop(0)` |
| `'roles' in user` | `user.has("roles")` |
| `if (title)` | `if title.is_truthy()` |
| `status === 'published'` | `status.is("published")` |
| `value === undefined`, `value === null`, `value == null` | `value.is_undefined()`, `value.is_null()`, `value.is_nullish()` |
| `typeof value === 'string'` | `value.type_of() == "string"` |
| `` `${value}` ``, `Number(value)` | `value.to_text()`, `value.to_number()` |
| `a \|\| b`, `a && b`, `a ?? b` as a value | `a.truthy_or(b)`, `a.truthy_and(b)`, `a.defined_or(b)` |
| `const { a = 1 } = data`, `(a = 1) => …`, where `null` stays `null` | `data.prop("a").given_or(1)` |
| `roles.includes('admin')`, `title.startsWith('a')` | `roles.includes("admin")`, `title.starts_with("a")` |
| `{ ...doc, title: 'a' }` | `doc.with("title", "a")` |
| `context.count = 1`, `data.meta.title = 'a'` | `context.assign("count", 1)`, `data.assign_at(&["meta", "title"], "a")` |
| `tags.push('a')`, `data.tags.push('a')` | `tags.append("a")`, `data.append_at(&["tags"], "a")` |
| `[...tags, 'a']` | `join_lists([tags, Some(json!(["a"]))])` |
| `a + b` when either can be a text | `add(a, b)` |
| `headers.get('x-tenant')` | `headers.header("x-tenant")`, which is `null` when it is missing |
| `tags.map(…)`, `tags.filter(…)`, `tags.some(…)` | `tags.list().map(|items| items.iter().map(…))` and so on |
| `Object.keys(doc)`, `JSON.stringify(doc)` | `keys(doc)`, `stringify(doc)` |
| `payload.logger.info('saved')`, `console.log('saved')` | `log::info("saved")` |
| `await new Promise((resolve) => setTimeout(resolve, 50))` | `sleep(50).await` |
| `await req.json()` | `read_json(&req).await?` |
| `try { … } catch (error) { … }` around calls that wait | `if let Err(error) = run_async(async { …; Ok(()) }).await { … }` |
| `new ValidationError({ errors: [{ path, message }] })` | `Error::validation(…, vec![field_error(path, message)])`, or `field_errors(errors)` for a computed list |
| `new APIError(message, status)` with a computed status | `Error::api(message, status_code(status)?)` |
| `await Promise.allSettled([…])` | a list of `settled(run_async(async { … }).await)` |
| `encodeURIComponent(slug)`, `new URLSearchParams({ slug })` | `encode_uri_component(slug)`, `search_params(…)` |
| `title.replace(/[^\w-]+/g, '-')`, `title.replaceAll(' ', '-')` | `title.replaced(pattern!(r"[^\w-]+", "g"), "-")`, `title.replaced_all(" ", "-")` |
| `title.replace(/\b\w/g, (letter) => letter.toUpperCase())` | `title.replaced_with(pattern!(r"\b\w", "g"), \|found\| found.group(0).upper_case().to_text())` |
| `/^v\d/.test(tag)`, `tag.match(/v(\d+)/)?.[1]`, `tag.split(/,\s*/)` | `pattern!(r"^v\d").test(tag)`, `tag.found(pattern!(r"v(\d+)")).prop(1)`, `tag.split(pattern!(r",\s*"))` |
| `title.slice(0, 10)`, `title.charAt(0)`, `code.padStart(3, '0')` | `title.slice(0, 10)`, `title.char_at(0)`, `code.pad_start(3, "0")` |
| `title.normalize('NFD')`, `title.indexOf('a')` | `title.normalized("NFD")`, `title.index_of("a")` |
| `parseInt(text, 10)`, `parseFloat(text)`, `price.toFixed(2)` | `parse_int(text, 10)`, `parse_float(text)`, `to_fixed(price, 2)` |
| `Math.random().toString(36)`, `size.toString(16)` | `in_radix(random(), 36)`, `in_radix(size, 16)` |
| `Math.max(a, b)`, `Math.random()`, `crypto.randomUUID()` | `largest([a, b])`, `random()`, `random_uuid()` |
| `a > b` when both can be a text | `a.is_above(b)`, also `is_below`, `is_at_least`, `is_at_most` |
| `[...items].sort((a, b) => a.order - b.order)` | `items.sorted(\|a, b\| a.prop("order").to_number() - b.prop("order").to_number())`, and `try_sorted` when the order can fail |
| `a.localeCompare(b)`, `new Intl.Collator('de', { numeric: true }).compare(a, b)` | `a.locale_compare(b)`, `Collator::new("de").numeric().compare(a, b)` |
| `new Date(doc.date).getTime()`, `new Date(time).toISOString()` | `time_of(doc.prop("date"))`, `iso_date(time)` |
| `date.setDate(date.getDate() + 7)`, `date.getUTCFullYear()` | `date = set_date(date, [get_date(date) + 7.0])`, `get_utc_full_year(date)` |
| `new Date(2026, 0, 31)`, `Date.UTC(2026, 0, 31)` | `local_time([2026.0, 0.0, 31.0])`, `utc_time([2026.0, 0.0, 31.0])` |
| `format(date, 'PPP', { locale: de })`, `addDays(date, 7)`, `isBefore(a, b)` of `date-fns` | `date_fns::format_in(date, "PPP", "de")?`, `date_fns::add_days(date, 7.0)`, `a < b` |
| `_.get(doc, path)`, `_.isEqual(a, b)`, `_.groupBy(items, 'status')` of `lodash` | `lodash::get(&doc, path)`, `lodash::is_equal(a, b)`, `lodash::group_by(items, "status")` |
| `slugify(title, { lower: true, strict: true })` | `Slug::new().lower().strict().of(title)?` |
| `z.object({ name: z.string().min(2) })`, `schema.safeParse(body).error?.flatten()` of `zod` | `zod::object([("name", zod::string().min(2))])`, `schema.safe_parse(body).error.flatten_error()` |
| `nanoid()`, `escapeHtml(text)` | `nanoid(21)`, `escaped_html(text)` |
| `process.env.SITE_URL \|\| 'http://localhost'` | `env::var("SITE_URL").ok().truthy_or("http://localhost")` |
| `const secret = requireEnv('SECRET')`, which throws while the app starts | `require_env("SECRET").or_exit()` |
| `process.env.NODE_ENV` | `node_env()`, `production` in a release build and `development` in a debug build unless it is set |
| `{ slug: 'posts', ...(isOn && { versions: true }) }` | `Collection::new("posts").when(is_on, \|options\| options.versions(true))` |
| `new Set(tags)`, `seen.has(tag)`, `[...seen]` | `Set::new(tags)`, `seen.contains(tag)`, `seen.values()` |
| `new Map()`, `totals.set(id, 1)`, `Object.fromEntries(totals)` | `Map::default()`, `totals.set(id, 1)`, `from_entries(totals.entries())` |
| `groups.set('a', new Set())`, `groups.get('a').add(1)`, `groups.get('a')?.has(1)` | `groups.set("a", Set::default().kept())`, `groups.get_mut("a").add_item(1)`, `groups.get("a").if_present(\|own\| own.has_item(1))` |
| `const hits = new Map()` at the top of a file, `hits.set(id, 1)` in a function | `static HITS: Shared<Map> = Shared::new(Map::default)`, `HITS.lock().set(id, 1)` |
| `const { password, ...rest } = user` | `without(&user, &["password"])` |
| `items.at(-1)`, `lists.flat()`, `tags.concat(more)` | `items.at(-1)`, `lists.flat()`, `tags.concat(more)` |
| `for (const item of data.items) item.seen = true` | `for item in objects_mut(data.place_at(&["items"])) { item.assign("seen", true); }` |
| `tags.push(...more)`, `tags.pop()`, `tags.shift()`, `tags.splice(1, 2, 'a')` | `tags.append_all(more)`, `tags.take_last()`, `tags.take_first()`, `tags.splice(1, 2, json!(["a"]))` |
| `data.tags.pop()`, `data.tags.sort()` | `data.take_last_at(&["tags"])`, `data.rearrange_at(&["tags"], \|list\| list.sorted_as_texts())` |
| `Math.max(...prices, 0)`, `flags \| 4`, `new Array(3)` | `largest(numbers(prices).into_iter().chain([0.0]))`, `to_int32(flags) \| 4`, `empty_list(3)` |
| `Math.imul(a, b)`, `Math.clz32(a)`, `Math.fround(a)` | `imul(a, b)`, `clz32(a)`, `fround(a)` |
| `Math.hypot(a, b)`, `Math.sign(a)`, `text.charCodeAt(0)`, `String.fromCharCode(65)` | `hypot([a, b])`, `sign(a)`, `text.char_code_at(0)`, `letters_of([65.0])` |
| `price.toLocaleString('de-CH', { style: 'currency', currency: 'CHF' })`, `new Intl.NumberFormat('fr', { maximumFractionDigits: 1 }).format(count)` | `NumberFormat::new("de-CH").currency("CHF").shown(price)`, `NumberFormat::new("fr").max_digits(1).format(count)` |
| `new Intl.DateTimeFormat('en', { timeZone }).formatToParts(day)`, a format that is kept in a `Map` | `DateFormat::new("en").try_time_zone(time_zone)?.format_to_parts(day)?`, `KeptFormat::of(formats.get("en"))?.format(day)?` |
| `payload.config.localization`, `payload.config.blocks` | `listed_localization(&cms.config)`, `listed_blocks(&cms.config)` |
| `await getAccessResults({ req })` | `access_results(&req).await?` |
| `date.toLocaleDateString('de', { month: 'long', timeZone: 'Europe/Zurich' })`, `date.toLocaleString()` | `DateFormat::new("de").month("long").time_zone("Europe/Zurich").format(date)`, `DateFormat::default().with_date().with_time().format(date)` |
| `Buffer.from(text).toString('base64')`, `atob(text)` | `recode(text, "utf8", "base64")`, `recode(text, "base64", "latin1")` |
| `bytes[0]`, `bytes.subarray(0, 16)`, `Buffer.concat([a, b])` | `byte_at(&bytes, 0)`, `byte_part(&bytes, 0, 16)`, `join_bytes([a, b])` |
| `JSON.parse(text)`, `JSON.stringify(doc, null, 2)`, `await req.text()` | `parse_json(text)?`, `stringify_with(doc, 2)`, `read_text(&req).await?` |
| `const form = await req.formData()`, `form.get('file')`, `file instanceof File`, `await file.arrayBuffer()` | `let form = read_form(&req).await?`, `form.entry("file")`, `file.is_file()`, `file.bytes()?` |
| `new URL(req.url).searchParams.get('page')`, `searchParams.getAll('tag')` | `req.uri.query_param("page")`, also `null` when it is missing, `req.uri.params().all("tag")` |
| `new URL(req.url)` | `request_url(&req)?` |
| `new URL('/a', site)`, `url.hostname`, `url.searchParams.set('a', 'b')`, `URL.canParse(text)` | `Url::based("/a", site)?`, `url.hostname()`, `url.set_param("a", "b")`, `Url::is_known(text)` |
| `sendMail(doc).catch(log)` without `await` | `in_background(async move { … })` |
| `await fetch(url, { method: 'POST', headers: { a: 'b' }, body })`, `answer.ok`, `await answer.json()` | `fetch(Fetch::new(url).method("POST").set("a", "b").body(body)).await?`, `answer.is_ok()`, `answer.json()?` |
| `return { ok: false, response }` in a function that others call | `Answer::of(json!({ "ok": false })).and(response)`, read with `.value` and `.response` |
| `error.code`, `error.cause?.detail`, `'code' in error` | `error.part("code")`, `error.part("cause").prop("detail")`, `!error.part("code").is_undefined()` |
| ``drizzle.execute(sql`SELECT * FROM "posts" WHERE "id" = ${id}`)`` | `req.cms.drizzle().execute(sql(r#"SELECT * FROM "posts" WHERE "id" = $1"#, [id])).await?` |
| `pool.query('SELECT * FROM "posts" WHERE "id" = $1', [id])` | `req.cms.drizzle().query("SELECT * FROM \"posts\" WHERE \"id\" = $1", [id]).await?` |
| ``sql.join(parts, sql` AND `)``, `sql.identifier(name)`, `sql.raw(text)` | `sql_list(parts, &sql(" AND ", []))`, `sql_name(name)`, `sql(text, [])` |
| `path.basename(file)`, `path.extname(file)`, `path.join('a', name)` | `basename(file, None::<String>)?`, `extname(file)?`, `join_paths(["a".string(), name.string()])?` |
| `args.where`, `args.draft = true`, `{ ...args, limit: 1 }` before an operation | `args.args.arg("where")`, `args.args.set_arg("draft", true)?`, `args.args.with_arg("limit", 1)?` |
| `Sentry.captureException(error, { tags })`, `Sentry.addBreadcrumb({ message })` | `capture_exception(&error, json!({ "tags": tags }))`, `add_breadcrumb(json!({ "message": message }))` |
| `Sentry.captureException(error.cause ?? error)`, an error as a value | `capture_value(&error.part("cause").defined_or(error.error_value()), json!({}))` |
| `{ ...req, user }` | `request_copy(&req).with(\|parts\| parts.user = user_of(user))` |
| `if (!req.headers)`, `req.method === 'POST'`, also of such a copy | `if !has_headers(&req)`, `method_of(&req).is("POST")` |
| `payload.db.findOne({ collection, where, req })` | `req.cms.db.find_one(&db_context(Some(&req)), FindOne::new(collection)…).await?` |
| `text(value, options)` of `payload/shared` | `args.valid_text(value)`, which gives `true` or the message |
| `new Response(csv, { headers: { 'Content-Type': 'text/csv' } })`, `new Response(await answer.arrayBuffer())` | `text_response(StatusCode::OK, csv).with_header("Content-Type", "text/csv")`, `bytes_response(StatusCode::OK, answer.bytes())` |
| `new Headers({ a: 'b' })`, `req.responseHeaders.set('a', 'b')` | `headers(json!({ "a": "b" }))?`, `set_response_header(&req, "a", "b")?` |
| `generateCookie({ name, value })`, `parseCookies(req.headers).get('a')` | `generate_cookie(json!({ "name": name, "value": value }))`, `req.headers.cookie("a")` |
| `await initTransaction(req)`, `await commitTransaction(req)` | `init_transaction(&mut req).await?`, `commit_transaction(&mut req).await?` |
| `randomBytes(20).toString('hex')`, `createHash('sha256').update(a).digest('hex')` | `random_hex(20)`, `sha256_hex(a)`, also `hmac_sha256_hex(key, a)` |
| `createHmac('sha512', key).update(a).digest('base64')`, `timingSafeEqual(Buffer.from(a), Buffer.from(b))` | `text_of(&hmac_sha512(key, a), "base64")`, `is_same_secret(a, b)` |
| `const hash = createHash('sha256')`, `hash.update(a)`, `hash.digest('hex')` | `let mut hash = Hash::sha256()`, `hash.add(a)`, `text_of(&hash.digest(), "hex")` |
| `BigInt(id) * 3n`, `key.toString(16)`, `BigInt.asUintN(64, key)` | `big_multiply(big_int(id)?, 3)?`, `big_text(key, 16)`, `as_uint_n(64, key)?`, all with an `i128` |
| `Promise.race` of some work and a time limit, `AbortSignal.timeout(5000)`, `new AbortController()` | `within(500, work).await?`, which gives `None` when it was too late, `Fetch::new(url).timeout(5000)`, `Aborter::new()` |
| `await readFile(file, 'utf8')`, `fs.existsSync(file)`, `path.resolve('data')` | `text_of(&fs::read_file(&file).await?, "utf8")`, `fs::exists_sync(&file)`, `resolved_path(["data".string()])?`, and `app_path("data")` for a fixed path |
| `error.status = 404`, `value.constructor.name`, `error.constructor.name` | `error.set_part("status", 404)`, `value.constructor_name()`, `error.class_name()` |
| `Object.values(groups)`, `Object.entries(groups)` in a loop that changes the groups | `values_mut(&mut groups)`, `entries_mut(&mut groups)` |
| `let total = 0`, changed in a function that another one calls while it waits | `let total_lock: Common<Option<Value>> = Common::new(Some(json!(0)))`, `total_lock.lock()` |
| `isNaN(sizes[0])` after `sizes = texts.map(Number)`, `Math.max(...sizes)` | `sizes.prop(0).kept_number().to_number().is_nan()`, which reads `null` as `NaN`, `largest(kept_numbers(&sizes))` |
| `[a, b].filter((own) => own !== undefined)`, `Object.fromEntries(items.map((item) => [item.id, item.note]))` | `[a, b].into_iter().flatten().collect::<Value>()`, `from_entries(…)` of `pair(item.prop("id"), item.prop("note"))`, which has no second item without a note |
| `price < lowest` after `let lowest = Infinity` | `price.is_below(lowest.missing_as(f64::INFINITY))` |
| `if (req.transactionID)` in work that goes on after the request | `open_transaction(&req).is_some()` |
| `payload.db.commitTransaction(id)`, `req: { payload, transactionID: id }` | `commit_if_open(cms, id.as_ref()).await?`, `request_in(cms, id.as_ref())` |

These methods work on every type that can stand for a JavaScript value: `Value`, `Document`, `User`, `Id`, texts, numbers, booleans, and `Option` or `Arc` of them.

## npm packages

`date_fns`, `lodash` and `slugify` follow `date-fns` 4.4.0, `lodash` 4.18.1 and `slugify` 1.6.9. [`tests/packages.mjs`](tests/packages.mjs) asks the real packages and writes their answers to `tests/packages.jsonl`, which a test compares:

```sh
mkdir /tmp/packages && cd /tmp/packages && bun add date-fns@4.4.0 lodash@4.18.1 slugify@1.6.9 escape-html@1.0.3
node crates/js/tests/packages.mjs /tmp/packages > crates/js/tests/packages.jsonl
```

A number after the folder asks that many times for each function, such as 400 for about 200,000 cases. The names of months and days in `src/date_fns/locales.json` come from `date-fns` too, with `node src/date_fns/locales.mjs /tmp/packages src/date_fns/locales.json`. See [NOTICE](NOTICE) for the licences.

`zod` follows `zod` 4.6.7. The hooks in [`crates/port/samples/src/schemas.ts`](../port/samples/src/schemas.ts) ask the real one, and a test of `cargohold-testapps` compares the answers of their ports.

## Numbers and dates of a country

`NumberFormat` and `DateFormat` write for the languages and countries that Node knows, 470 in all. What they need to know is in `src/intl/locales.json`, which `src/intl/locales.mjs` collects from Node. [`tests/intl.mjs`](tests/intl.mjs) asks Node for random numbers, dates and options, and a test compares the answers. The files here come from Node 24.24 with ICU 78.3. To renew them:

```sh
node crates/js/src/intl/locales.mjs crates/js/src/intl/locales.json
node crates/js/tests/intl.mjs 1 > crates/js/tests/intl.jsonl
```

With `400` instead of `1` it asks for about 270,000 cases. `CARGOHOLD_INTL_CASES=<file> cargo test -p cargohold-js --test intl` compares another file than the one in the repository.

They do not write names of time zones, shortened numbers such as `1.2M`, units, names of currencies, or dates of calendars other than the Gregorian and the Thai one.

## Differences

- Reading a property of `undefined` gives `undefined`. In JavaScript it throws an error unless it is written with `?.`.
- A property that is set to `undefined` is not there, so `keys` leaves it out. In JavaScript the object keeps the name. So `{ ...one, ...two }` does not remove a property of `one` that is `undefined` in `two`. `with_all_of(two, &["note"])` does, and the port tool writes it where `two` is an object of the same function.
- An `undefined` inside of a list or a `Set` is `null`, also in a calculation. A `Map` keeps the difference for its values.
- Two objects or lists are the same if they are the same place in memory, as in JavaScript. A copy is not the same.
- Changing a property of `undefined` or adding to a list that is missing does nothing. In JavaScript it throws an error.
- A pattern reads an emoji as one character. JavaScript reads two, unless the pattern has the flag `u`. So `.` without `+` finds one match in Rust and two in JavaScript.
- Dates are numbers, the milliseconds since 1970. A date that is not valid is `NaN`. Days and hours are those of the server's time zone, as in Node.
- Numbers and dates without a language are written like in `en-US`, whatever the language of the server is. So are those for a language that is not known.
- A date in a time zone that is not known is written in the one of the server, and a date that is not valid gives `Invalid Date`. `Intl.DateTimeFormat` throws a `RangeError`, and so do `try_time_zone` and `try_format`, which the port tool writes.
- `is_same_secret` gives `false` for texts of different length. `timingSafeEqual` throws an error.
- `sin`, `cos`, `exp`, `log` and their relatives can differ from Node in the last of 16 digits.
- `iso_date` of a date that is not valid gives `undefined`. `toISOString` throws an error, and so does `valid_iso_date`, which the port tool writes in functions that can fail.
- `date_fns::parse_iso` of a value that is not a text gives `NaN`. In JavaScript it throws an error.
- An integer such as `5n` has 128 bits at most. One that is larger is a `RangeError`.
- `fetch` reads the whole answer before it returns, so its time limit covers the body too. `within` lets the work go on after the time limit, as `Promise.race` does, but its result is lost.
- `create_auth_token` stores the new session of the user it gets. Payload writes all fields of that user back, also those that were changed in the meantime.
- A request is not shared like in JavaScript. `init_transaction` changes the `req` it gets, so pass that one on.
- `revalidatePath` and `revalidateTag` belong to the cache of Next.js, which is not part of the server any more. `revalidate_path` and `revalidate_tag` tell the website with a request to `REVALIDATE_URL`, [as the port tool's README describes](../port/README.md#a-website-with-nextjs).
