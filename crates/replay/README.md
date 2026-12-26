# cargohold-replay

Calls the functions of a ported app with recorded arguments and compares the answers with those of the original. The recordings come from [`@cargohold/recorder`](../../packages/recorder/README.md).

```rust
#[tokio::test]
async fn functions_answer_like_the_original() {
    let config = app::config(Config::new("secret", Memory));
    let report = replay(config, Path::new("recordings/app.jsonl")).await.unwrap();
    assert_eq!(report.differences(), 0, "{report}");
}
```

The report shows the first difference of each function:

```text
- collections.posts.access.read, 3 calls differ:
  at       answer
  expected true
  actual   false
  args     [{"req":{"user":{"id":1}}}]
```

- Compared are the answer, changes of the document and of the context, and the message of an error.
- `undefined` and `null` count as equal, and so do two filters that ask the same, such as `{ and: [a] }` and `a`. A time counts as equal when both are the time of the call.
- `NaN` and `Infinity` inside of an answer count as `null`, which is what they become in JSON.
- Functions that are not ported yet are listed, but are no difference.
- There is no database behind the app. A function that calls the Local API is listed as not ported.
- Handlers of tasks and workflows, and hooks that run before or after an operation, are listed as not supported yet.
