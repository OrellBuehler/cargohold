use std::sync::Arc;

use cargohold_contracts::{
    Context, Document, DocumentRef, Error, Id, Operation, User, Value, document, json,
};
use cargohold_js::{
    Append, Assign, AssignShared, Found, Header, Js, Pattern, Prop, add, entries, iso_date,
    join_lists, keys, largest, parse_float, parse_int, pattern, random, random_uuid, run,
    run_async, sleep, smallest, stringify, time_of, to_fixed, values,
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

#[test]
fn patterns_replace_like_javascript() {
    let slug = |text: &str| {
        text.trimmed()
            .replaced(pattern!(" ", "g"), "-")
            .replaced(pattern!(r"[^\w-]+", "g"), "")
            .lower_case()
    };
    assert!(slug(" Hello, World & Söhne 😀 ").is("hello-world--shne-"));
    let kebab = "someCamel Case_Text"
        .replaced(pattern!("([a-z])([A-Z])", "g"), "$1-$2")
        .replaced(pattern!(r"\s+", "g"), "-");
    assert!(kebab.is("some-Camel-Case_Text"));
    let cases = [
        ("a.b.c", pattern!(r"\."), "-", "a-b.c"),
        ("abc", pattern!("", "g"), "-", "-a-b-c-"),
        ("aé", pattern!("", "g"), "-", "-a-é-"),
        ("abc", pattern!("b"), "[$&|$`|$'|$$|$1]", "a[b|a|c|$|$1]c"),
        ("ab", pattern!("(?<x>a)(b)?"), "$<x>$2$3$01$10", "ab$3aa0"),
        ("ABC", pattern!("b", "gi"), "$", "A$C"),
        ("ac", pattern!("a(b)?"), "[$1]", "[]c"),
        ("ab", pattern!("(a)"), "$<x>", "$<x>b"),
    ];
    for (text, pattern, by, expected) in cases {
        assert_eq!(text.replaced(pattern, by).as_deref(), Some(expected));
    }
    assert!("a a".replaced("a", "$&$1").is("a$1 a"));
    assert!("a a".replaced_all("a", "b").is("b b"));
    assert!("aa".replaced(pattern!("a"), None::<&str>).is("undefineda"));
    assert!(json!(5).replaced("5", "6").is_undefined());
    let title = "hello big world".replaced_with(pattern!(r"(^|\s)\w", "g"), |found: &Found| {
        found.group(0).upper_case().to_text()
    });
    assert!(title.is("Hello Big World"));
}

#[test]
fn patterns_find_and_split_like_javascript() {
    assert!(pattern!("^a", "i").test("Abc") && !pattern!("^b").test("abc"));
    assert!(pattern!("undefined").test(None::<&str>));
    let version = "v1.20-beta".found(pattern!(r"^v(\d+)\.(\d+)(\+x)?"));
    assert!(version.prop(1).is("1") && version.prop(2).is("20"));
    assert_eq!(version, Some(json!(["v1.20", "1", "20", null])));
    assert_eq!(
        "a1b22".found(pattern!(r"\d+", "g")),
        Some(json!(["1", "22"]))
    );
    assert!("abc".found(pattern!("x", "g")).is_null() && "abc".found(pattern!("x")).is_null());
    let cases = [
        ("a, b,c", pattern!(r"\s*,\s*"), json!(["a", "b", "c"])),
        ("a1b2", pattern!(r"(\d)"), json!(["a", "1", "b", "2", ""])),
        ("abc", pattern!(""), json!(["a", "b", "c"])),
        ("", pattern!(""), json!([])),
        ("", pattern!(","), json!([""])),
        (",a", pattern!(",*"), json!(["", "a"])),
    ];
    for (text, pattern, expected) in cases {
        assert_eq!(Js::split(text, pattern), Some(expected));
    }
    assert_eq!(Js::split("abc", ""), Some(json!(["a", "b", "c"])));
    assert!(Pattern::new("(", "").is_err());
}

#[test]
fn parts_of_texts_and_lists_follow_javascript() {
    let text = "a😀bc";
    assert!(text.slice(-2, None::<f64>).is("bc") && text.slice(0, 3).is("a😀"));
    assert!(text.slice(3, 1).is("") && text.slice(None::<f64>, -1).is("a😀b"));
    assert_eq!(json!([1, 2, 3]).slice(1, None::<f64>), Some(json!([2, 3])));
    assert!("abcd".substring(3, 1).is("bc") && "abcd".substring(-3, f64::NAN).is(""));
    assert!("abc".char_at(0).is("a") && "abc".char_at(5).is(""));
    assert!("a😀b".index_of("b").is(3) && json!([1, 2]).index_of(2).is(1));
    assert!("abc".index_of("x").is(-1));
    assert!("7".pad_start(3, "0").is("007") && "7".pad_end(6, "ab").is("7ababa"));
    assert!("abc".pad_start(2, None::<&str>).is("abc"));
    let plain = "Crème brûlée"
        .normalized("NFD")
        .replaced(pattern!(r"[\u0300-\u036f]", "g"), "");
    assert!(plain.is("Creme brulee"));
}

#[test]
fn numbers_are_read_and_written_like_javascript() {
    let numbers = [
        (parse_int("12px", 10), 12.0),
        (parse_int(" -0x1F", 0), -31.0),
        (parse_int("101", 2), 5.0),
        (parse_int(12.9, 10), 12.0),
        (parse_float("3.25abc"), 3.25),
        (parse_float("1e3x"), 1000.0),
        (parse_float("1e"), 1.0),
        (parse_float("-.5"), -0.5),
        (parse_float("-Infinityx"), f64::NEG_INFINITY),
        (largest([1.0, 3.0]), 3.0),
        (smallest([1.0, 3.0]), 1.0),
    ];
    for (number, expected) in numbers {
        assert_eq!(number, expected);
    }
    let unclear = [
        parse_int("", 10),
        parse_int("x", 10),
        parse_int("1", 1),
        parse_float("."),
        parse_float(None::<&str>),
        largest([1.0, f64::NAN]),
    ];
    assert!(unclear.iter().all(|number| number.is_nan()));
    let texts = [
        (1.005, 2, "1.00"),
        (1.25, 1, "1.3"),
        (2.5, 0, "3"),
        (-2.5, 0, "-3"),
        (9.995, 2, "9.99"),
        (99.99, 1, "100.0"),
        (0.0, 2, "0.00"),
        (1e21, 2, "1e+21"),
        (f64::NAN, 2, "NaN"),
    ];
    for (number, digits, expected) in texts {
        assert_eq!(to_fixed(number, digits), expected);
    }
}

#[test]
fn values_and_dates_are_ordered() {
    assert!("10".is_below("9") && json!("10").is_above(9));
    assert!(json!(null).is_at_most(0) && !None::<f64>.is_at_most(0));
    assert!("b".is_at_least("a"));
    let date = "2026-12-25T10:00:00.000Z";
    assert_eq!(iso_date(time_of(date)).as_deref(), Some(date));
    assert_eq!(
        iso_date(time_of(0)).as_deref(),
        Some("1970-01-01T00:00:00.000Z")
    );
    assert!(time_of("soon").is_nan() && iso_date(f64::NAN).is_none());
    assert!(time_of(None::<&str>).is_nan() && time_of(json!(null)) == 0.0);
}

#[test]
fn lists_are_sorted_into_a_new_one() {
    let items = json!([{ "order": 3 }, { "order": 1 }, { "order": 2 }]);
    let order = |item: &Value| item.prop("order").to_number();
    let sorted = items.sorted(|one, two| order(one) - order(two));
    assert_eq!(
        sorted,
        Some(json!([{ "order": 1 }, { "order": 2 }, { "order": 3 }]))
    );
    assert_eq!(json!([10, 9, 1]).sorted_as_texts(), Some(json!([1, 10, 9])));
    assert_eq!(json!([1, 2]).reversed(), Some(json!([2, 1])));
}

#[test]
fn random_values_have_their_form() {
    let id = random_uuid();
    let form = pattern!("^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$");
    assert!(form.test(&id), "{id}");
    assert_ne!(id, random_uuid());
    assert!((0..100).all(|_| (0.0..1.0).contains(&random())));
}
