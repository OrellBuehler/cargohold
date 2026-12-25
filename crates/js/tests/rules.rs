use std::sync::Arc;

use cargohold_contracts::{
    Context, Document, DocumentRef, Error, Id, Operation, User, Value, document, json,
};
use cargohold_js::{
    Append, Assign, AssignShared, Header, Js, Prop, add, entries, join_lists, keys, run, run_async,
    sleep, stringify, values,
};
use http::{HeaderMap, HeaderValue};

#[test]
fn truthiness_follows_javascript() {
    let falsy = [json!(null), json!(false), json!(0), json!(-0.0), json!("")];
    assert!(falsy.iter().all(|value| !value.is_truthy()));
    let truthy = [json!("0"), json!("false"), json!([]), json!({}), json!(-1)];
    assert!(truthy.iter().all(Js::is_truthy));
    assert!(!None::<&Value>.is_truthy());
    assert!(!f64::NAN.is_truthy());
    assert!(Id::Text("a".into()).is_truthy());
    assert!(!Some(Id::Number(0)).is_truthy());
}

#[test]
fn missing_and_null_are_different() {
    let document = document! { "empty": null };
    assert!(document.prop("empty").is_null());
    assert!(document.prop("missing").is_undefined());
    assert!(!document.prop("missing").is(document.prop("empty")));
    assert!(document.prop("missing").is_nullish() && document.prop("empty").is_nullish());
    assert!(document.has("empty") && !document.has("missing"));
    assert_eq!(document.prop("empty").type_of(), "object");
    assert_eq!(document.prop("missing").type_of(), "undefined");
}

#[test]
fn strict_equality_compares_types() {
    assert!(json!(1).is(1) && json!(1.0).is(1) && json!("1").is("1"));
    assert!(!json!(1).is("1") && !json!(null).is(false) && !json!([]).is(json!([])));
    assert!(!f64::NAN.is(f64::NAN));
    let document = document! { "group": {} };
    assert!(document.prop("group").is(document.prop("group")));
    assert!(Operation::Create.is("create"));
}

#[test]
fn properties_are_read_through_every_wrapper() {
    let user = Some(User::new(
        "users",
        document! { "id": 7, "roles": ["admin", 3], "tenants": [{ "slug": "a" }] },
    ));
    assert!(user.prop("collection").is("users"));
    assert!(user.prop("roles").includes("admin") && user.prop("roles").includes(3));
    assert!(!user.prop("roles").includes("3") && !user.prop("groups").includes("admin"));
    let slug = user.prop("tenants").prop(0).prop("slug");
    assert!(slug.is("a"));
    assert!(None::<User>.prop("roles").prop(0).is_undefined());

    let data = Some(Arc::new(document! { "title": "hello" }));
    assert!(data.prop("title").starts_with("he") && data.prop("title").includes("ell"));
    let sibling = DocumentRef::from(document! { "title": "x" });
    assert!(sibling.prop("title").is("x"));
}

#[test]
fn text_and_numbers_convert_like_javascript() {
    let texts = [
        (json!(1.0), "1"),
        (json!(1e21), "1e+21"),
        (json!([1, null, [2, 3], {}]), "1,,2,3,[object Object]"),
        (json!(null), "null"),
    ];
    for (value, text) in texts {
        assert_eq!(value.to_text(), text);
    }
    assert_eq!(None::<&Value>.to_text(), "undefined");
    let numbers = [
        ("", 0.0),
        (" 12 ", 12.0),
        ("0x1F", 31.0),
        ("-1.5e2", -150.0),
        (".5", 0.5),
    ];
    for (text, number) in numbers {
        assert!(text.to_number().is(number), "{text}");
    }
    for text in ["12px", "inf", "nan", "infinity", "1 2", "0x", "+"] {
        assert!(text.to_number().is_nan(), "{text}");
    }
    assert!(None::<&Value>.to_number().is_nan());
    assert!(json!([5]).to_number().is(5) && json!([]).to_number().is(0));
    assert_eq!("a😀".length(), Some(3));
}

#[test]
fn undefined_removes_a_property() {
    let document = document! { "a": 1, "b": 2 }
        .with("a", "one")
        .with("b", None::<Value>)
        .with_all(json!({ "c": true }))
        .with_all(None::<Document>);
    assert_eq!(document, document! { "a": "one", "c": true });

    let context = Context::default();
    context.assign("a", 1);
    assert!(context.get("a").is(1));
    context.assign("a", None::<Value>);
    assert!(context.get("a").is_undefined());
}

#[test]
fn logical_operators_give_a_value() {
    let document = document! { "empty": "", "zero": 0, "nothing": null, "title": "a" };
    assert!(document.prop("empty").truthy_or("b").is("b"));
    assert!(document.prop("title").truthy_or("b").is("a"));
    assert!(document.prop("empty").defined_or("b").is(""));
    assert!(document.prop("nothing").defined_or("b").is("b"));
    assert!(document.prop("missing").defined_or("b").is("b"));
    assert!(document.prop("zero").truthy_and("b").is(0));
    assert!(document.prop("missing").truthy_and("b").is_undefined());
}

#[test]
fn headers_are_text() {
    let headers = HeaderMap::from_iter([(http::header::ORIGIN, HeaderValue::from_static("a"))]);
    assert!(headers.header("Origin").is("a"));
    assert_eq!(headers.header("x-missing"), None);
}

#[test]
fn lists_grow_and_join() {
    let mut data = document! { "tags": ["a"], "groups": [{ "tags": [] }] };
    data.append_at(&["tags"], "b");
    data.append_at(&["groups", "0", "tags"], 1);
    data.append_at(&["missing"], 1);
    assert_eq!(
        json!(data),
        json!({ "tags": ["a", "b"], "groups": [{ "tags": [1] }] })
    );
    let mut list = Some(json!([1]));
    list.append(None::<Value>);
    assert_eq!(list, Some(json!([1, null])));
    assert_eq!(
        join_lists([list, None, Some(json!(["x"])), Some(json!("yz"))]),
        json!([1, null, "x", "y", "z"])
    );
}

#[test]
fn nested_values_are_assigned() {
    let mut data = Some(json!({ "group": { "a": 1 }, "list": [{}] }));
    data.assign_at(&["group", "a"], 2);
    data.assign_at(&["list", "0", "b"], "x");
    data.assign_at(&["list", "2"], true);
    data.assign_at(&["missing", "b"], "x");
    assert_eq!(
        data,
        Some(json!({ "group": { "a": 2 }, "list": [{ "b": "x" }, null, true] }))
    );
}

#[test]
fn plus_adds_numbers_and_joins_texts() {
    assert_eq!(add(1, 2.5), json!(3.5));
    assert_eq!(add(json!(null), true), json!(1));
    assert_eq!(add("a", 1), json!("a1"));
    assert_eq!(add(json!([1, 2]), None::<Value>), json!("1,2undefined"));
    assert!(
        add(None::<Value>, 1)
            .to_json()
            .is_some_and(|sum| sum.is_null())
    );
}

#[test]
fn objects_are_listed_in_their_order() {
    let data = document! { "b": 1, "a": [2] };
    assert_eq!(keys(&data), json!(["b", "a"]));
    assert_eq!(values(&data), json!([1, [2]]));
    assert_eq!(entries(&data), json!([["b", 1], ["a", [2]]]));
    assert_eq!(keys(json!(["x"])), json!(["0"]));
    assert_eq!(stringify(&data), r#"{"b":1,"a":[2]}"#);
}

#[test]
fn texts_split_and_lists_join() {
    assert_eq!(json!("a-b").split("-"), Some(json!(["a", "b"])));
    assert_eq!(json!("ab").split(""), Some(json!(["a", "b"])));
    assert_eq!(json!([1, null, "x"]).join("-"), Some("1--x".into()));
    assert_eq!(Js::to_id(&json!(3)), Id::Number(3));
    assert_eq!(Js::to_id(&json!("3")), Id::Text("3".into()));
}

#[tokio::test]
async fn an_error_ends_only_the_work_it_belongs_to() {
    let failed = run_async::<()>(async { Err(Error::internal("no")) }).await;
    assert!(failed.is_err());
    assert_eq!(run(|| 1), 1);
    let start = std::time::Instant::now();
    sleep(20).await;
    sleep(-1).await;
    sleep("x").await;
    assert!(start.elapsed() >= std::time::Duration::from_millis(20));
}
