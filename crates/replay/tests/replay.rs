use std::{fs, path::Path};

use cargohold_contracts::{
    Access, AccessArgs, Collection, Config, FieldHookArgs, FieldHookOutput, Memory, ValidateArgs,
    Validity, Value, field, text,
};
use cargohold_replay::{Report, replay};

const RECORDINGS: &str = r#"
{"function":"collections.posts.access.read","args":[{"req":{"user":{"id":1,"roles":["admin"]}}}],"result":true,"at":"2026-01-01T00:00:00.000Z"}
{"function":"collections.posts.access.read","args":[{"req":{"user":null}}],"result":{"and":[{"_status":{"equals":"published"}}]},"at":"2026-01-01T00:00:00.000Z"}
{"function":"collections.posts.fields.0.validate","args":["",{"req":{}}],"result":"Too short","at":"2026-01-01T00:00:00.000Z"}
{"function":"collections.posts.fields.0.validate","args":[{"$undefined":true},{"req":{}}],"result":true,"at":"2026-01-01T00:00:00.000Z"}
{"function":"collections.posts.fields.0.hooks.beforeChange.0","args":[{"value":"a","field":{"name":"title"},"siblingData":{"title":"a"},"req":{"context":{}}}],"after":[{"value":"a","field":{"name":"title"},"siblingData":{"title":"a","changed":true},"req":{"context":{"runs":1}}}],"result":"A","at":"2026-01-01T00:00:00.000Z"}
{"function":"collections.posts.hooks.afterChange.0","args":[{}],"at":"2026-01-01T00:00:00.000Z"}
"#;

fn config(shout: impl Fn(String) -> String + Send + Sync + 'static) -> Config {
    let title = text("title")
        .validate(|args: ValidateArgs| match args.value {
            Some(value) if value == "" => Validity::Invalid("Too short".into()),
            _ => Validity::Valid,
        })
        .before_change(move |args: FieldHookArgs| {
            args.req.context.set("runs", 1);
            let value = args.value.as_ref().and_then(Value::as_str);
            FieldHookOutput::value(shout(value.unwrap_or_default().into()))
                .set_sibling("changed", true)
        });
    Config::new("secret", Memory).collection(
        Collection::new("posts")
            .read_access(|args: AccessArgs| match args.req.user {
                Some(_) => Access::Allow,
                None => Access::Where(field("_status").equals("published")),
            })
            .field(title),
    )
}

async fn run(name: &str, config: Config) -> Report {
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&file, RECORDINGS.trim()).unwrap();
    replay(config, &file).await.unwrap()
}

#[tokio::test]
async fn the_same_answers_pass() {
    let report = run("same.jsonl", config(|text| text.to_uppercase())).await;
    assert_eq!(report.differences(), 0, "{report}");
    assert_eq!(report.functions["collections.posts.access.read"].same, 2);
    let hook = &report.functions["collections.posts.hooks.afterChange.0"];
    assert!(hook.not_ported.is_some());
}

#[tokio::test]
async fn another_answer_is_shown_with_its_place() {
    let report = run("other.jsonl", config(|text| text)).await;
    assert_eq!(report.differences(), 1, "{report}");
    let hook = &report.functions["collections.posts.fields.0.hooks.beforeChange.0"];
    assert!(hook.different[0].starts_with("  at       answer.value\n  expected \"A\""));
}
