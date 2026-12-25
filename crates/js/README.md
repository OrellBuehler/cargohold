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
| `roles.includes('admin')`, `title.startsWith('a')` | `roles.includes("admin")`, `title.starts_with("a")` |
| `{ ...doc, title: 'a' }` | `doc.with("title", "a")` |
| `context.count = 1` | `context.assign("count", 1)` |
| `headers.get('x-tenant')` | `headers.header("x-tenant")` |
| `tags.map(…)`, `tags.filter(…)`, `tags.some(…)` | `tags.list().map(|items| items.iter().map(…))` and so on |
| `encodeURIComponent(slug)`, `new URLSearchParams({ slug })` | `encode_uri_component(slug)`, `search_params(…)` |

These methods work on every type that can stand for a JavaScript value: `Value`, `Document`, `User`, `Id`, texts, numbers, booleans, and `Option` or `Arc` of them.

## Differences

- Reading a property of `undefined` gives `undefined`. In JavaScript it throws an error unless it is written with `?.`.
- Two objects or lists are the same if they are the same place in memory, as in JavaScript. A copy is not the same.
