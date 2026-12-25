use std::sync::Arc;

use cargohold_contracts::{
    Context, Document, DocumentRef, Id, Operation, User, Value, document, json,
};
use cargohold_js::{Assign, AssignShared, Header, Js, Prop};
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
