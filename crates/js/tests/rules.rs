use std::sync::Arc;

use cargohold_contracts::{
    Context, Document, DocumentRef, Error, Id, Operation, SelectOption, User, Value, document, json,
};
use cargohold_js::{
    Append, Assign, AssignShared, Collator, ErrorPart, Found, Header, Js, Map, Pattern, Prop,
    Query, Set, Take, Url, When, add, byte_at, byte_list, byte_part, bytes_of, clz32, context_of,
    date_text, entries, field_errors, from_entries, fround, get_date, get_day, get_full_year,
    get_hours, get_timezone_offset, get_utc_hours, imul, in_radix, iso_date, join_bytes,
    join_lists, keys, largest, list_of, local_time, numbers, parse_float, parse_int, pattern,
    random, random_uuid, recode, run, run_async, set_date, set_full_year, set_hours, set_month,
    set_utc_hours, settled, sleep, smallest, status_code, stringify, sum_of, text_of, time_of,
    to_fixed, to_int32, try_sort_documents, user_of, utc_time, values, without,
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
    let list = vec![json!({ "text": "a" })];
    assert!(list.prop(0).prop("text").is("a") && list.prop("1").is_undefined());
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
    assert!(document.prop("nothing").given_or("b").is_null());
    assert!(document.prop("missing").given_or("b").is("b"));
    assert!(document.prop("zero").truthy_and("b").is(0));
    assert!(document.prop("missing").truthy_and("b").is_undefined());
}

#[test]
fn headers_are_text() {
    let headers = HeaderMap::from_iter([(http::header::ORIGIN, HeaderValue::from_static("a"))]);
    assert!(headers.header("Origin").is("a"));
    let missing = headers.header("x-missing");
    assert!(missing.is_none() && missing.is_null() && !missing.is_undefined());
    assert_eq!(
        (missing.to_json(), missing.to_text()),
        (Some(json!(null)), "null".into())
    );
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
    data.assign_at(&["list", "length"], 1);
    assert_eq!(data.prop("list"), Some(&json!([{ "b": "x" }])));
    data.assign_at(&["list", "length"], 3);
    assert_eq!(data.prop("list"), Some(&json!([{ "b": "x" }, null, null])));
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

#[test]
fn dates_follow_the_time_zone_of_the_server() {
    let is_child = std::env::var("TZ").is_ok_and(|zone| zone == "Europe/Zurich");
    if !is_child {
        let own = std::env::current_exe().unwrap();
        let name = "dates_follow_the_time_zone_of_the_server";
        let mut child = std::process::Command::new(own);
        let output = child.env("TZ", "Europe/Zurich").args(["--exact", name]);
        assert!(output.output().unwrap().status.success());
        return;
    }
    let time = time_of("2024-03-30T23:30:00Z");
    assert_eq!(
        [get_date(time), get_hours(time), get_day(time)],
        [31.0, 0.0, 0.0]
    );
    assert_eq!(
        [get_utc_hours(time), get_timezone_offset(time)],
        [23.0, -60.0]
    );
    assert_eq!(date_text(time).as_deref(), Some("Sun Mar 31 2024"));
    let iso = |time| iso_date(time).unwrap();
    assert_eq!(
        iso(set_hours(time, [2.0, 30.0])),
        "2024-03-31T01:30:00.000Z"
    );
    assert_eq!(iso(set_date(time, [32.0])), "2024-03-31T22:30:00.000Z");
    assert_eq!(
        iso(set_month(time, [-1.0, 0.0])),
        "2023-11-29T23:30:00.000Z"
    );
    assert_eq!(
        iso(set_full_year(f64::NAN, [2024.0])),
        "2023-12-31T23:00:00.000Z"
    );
    assert_eq!(iso(set_utc_hours(time, [24.0])), "2024-03-31T00:30:00.000Z");
    assert_eq!(
        iso(local_time([2024.0, 9.0, 27.0, 2.0, 30.0])),
        "2024-10-27T00:30:00.000Z"
    );
    assert_eq!(iso(utc_time([99.0, 11.0])), "1999-12-01T00:00:00.000Z");
    assert_eq!(iso(time_of("2024-07-01T10:00")), "2024-07-01T08:00:00.000Z");
    assert_eq!(iso(time_of("2024-07-01")), "2024-07-01T00:00:00.000Z");
    assert!(set_hours(f64::NAN, [1.0]).is_nan() && get_full_year(f64::NAN).is_nan());
    assert_eq!(date_text(f64::NAN), None);
}

#[test]
fn sets_and_maps_keep_the_order_of_their_items() {
    let mut set = Set::new(json!(["b", 1, "a", 1.0, "b"]));
    assert_eq!(set.values(), json!(["b", 1, "a"]));
    assert!(set.contains(1) && set.contains("a") && !set.contains("1"));
    set.add("c");
    assert!(set.delete("b") && !set.delete("b") && set.len() == 3);
    assert_eq!(set.values(), json!([1, "a", "c"]));
    assert_eq!(Set::new("aba").values(), json!(["a", "b"]));
    assert!(Set::new(None::<Value>).is_empty());

    let mut map = Map::new(json!([["a", 1], [2, []]]));
    map.set("a", 3);
    map.set("b", json!({}));
    map.get_mut(2).append("x");
    map.get_mut("b").assign("c", true);
    map.get_mut("missing").assign("c", true);
    assert!(map.get("a").is(3) && map.contains(2) && map.get("2").is_undefined());
    assert_eq!(
        map.entries(),
        json!([["a", 3], [2, ["x"]], ["b", { "c": true }]])
    );
    assert_eq!(from_entries(map.entries()).prop("2"), Some(&json!(["x"])));
    assert!(map.delete(2) && map.len() == 2);
    assert_eq!(
        (map.keys(), map.values()),
        (json!(["a", "b"]), json!([3, { "c": true }]))
    );
}

#[test]
fn lists_are_joined_and_taken_apart() {
    let list = json!([1, [2, [3]], "a"]);
    assert_eq!(list.flat(), Some(json!([1, 2, [3], "a"])));
    assert_eq!(list.at(-1), Some("a".into()));
    assert_eq!(
        (list.at(0), list.at(3), list.at(-4)),
        (Some(1.into()), None, None)
    );
    assert_eq!(
        ("abc".at(-1), "abc".at(5), "abc".at(-4)),
        (Some("c".into()), None, None)
    );
    assert_eq!(
        json!([1]).concat(json!([2, 3])).concat(4),
        Some(json!([1, 2, 3, 4]))
    );
    assert_eq!("a".concat(1), Some("a1".into()));
    let rest = without(document! { "a": 1, "b": 2, "c": 3 }, &["a", "d"]);
    assert_eq!(rest, document! { "b": 2, "c": 3 });
}

#[test]
fn texts_are_encoded_like_node() {
    assert_eq!(recode("héllo?>", "utf8", "base64"), "aMOpbGxvPz4=");
    assert_eq!(recode("héllo?>", "utf8", "base64url"), "aMOpbGxvPz4");
    assert_eq!(recode("aMOp bGxv", "base64", "utf8"), "héllo");
    assert_eq!(recode("aMOpbGxvPz4", "base64", "utf8"), "héllo?>");
    assert_eq!(recode("é", "latin1", "base64"), "6Q==");
    assert_eq!(recode("é", "utf8", "hex"), "c3a9");
    assert_eq!(recode("c3a9zz41", "hex", "utf8"), "é");
}

#[test]
fn bytes_are_read_and_cut_like_in_node() {
    let bytes = join_bytes([
        bytes_of(json!([1, 2, 255, 256, -1, "7", null]), "utf8"),
        bytes_of("ü", "utf8"),
    ]);
    assert_eq!(text_of(&bytes, "hex"), "0102ff00ff0700c3bc");
    assert_eq!(byte_at(&bytes, 2), Some(json!(255)));
    assert_eq!(byte_at(&bytes, -1), None);
    assert_eq!(byte_at(&bytes, 0.5), None);
    assert_eq!(byte_at(&bytes, 9), None);
    let part = |from: f64, until: Option<f64>| byte_list(&byte_part(&bytes, from, until));
    assert_eq!(part(-2.0, None), json!([195, 188]));
    assert_eq!(part(1.0, Some(3.0)), json!([2, 255]));
    assert_eq!(part(3.0, Some(1.0)), json!([]));
    assert_eq!(text_of(&bytes_of("aü", "utf8"), "ascii"), "aC<");
    assert_eq!(text_of(&bytes_of("aü", "ascii"), "hex"), "61fc");
}

#[test]
fn keys_that_are_numbers_come_first() {
    let own = Document::new()
        .with("b", 1)
        .with("10", 2)
        .with("a", 3)
        .with("9", 4)
        .with("09", 5)
        .with("10", 6);
    assert_eq!(keys(&own), json!(["9", "10", "b", "a", "09"]));
    assert!(own.prop("10").is(6));
    let pairs = json!([["z", 1], ["2", 2], ["1", 3]]);
    assert_eq!(keys(from_entries(pairs)), json!(["1", "2", "z"]));
}

#[test]
fn a_sum_with_a_missing_value_is_not_a_number() {
    assert!(sum_of(1, None::<&Value>).is_nan() && add(1, None::<&Value>).is_null());
    assert!(sum_of("1", 2).is(12) && sum_of(1, 2).is(3));
}

#[test]
fn letters_of_a_text_have_an_index() {
    let name = json!("Zoë");
    assert!(name.prop(0).is("Z") && name.prop(2).is("ë") && name.prop(3).is_undefined());
    assert!(name.prop("1").is("o") && name.prop("length").is_undefined());
    assert!(
        name.prop(1.0).is("o") && name.prop(0.5).is_undefined() && name.prop(-1.0).is_undefined()
    );
}

#[test]
fn items_are_taken_out_of_lists() {
    let mut list = Some(json!([1, 2, 3, 4, 5]));
    assert!(list.take_first().is(1) && list.take_last().is(5));
    assert_eq!(list.splice(-2, 1, json!(["a", "b"])), Some(json!([3])));
    assert_eq!(list, Some(json!([2, "a", "b", 4])));
    assert_eq!(
        list.splice(1, None::<Value>, json!([])),
        Some(json!(["a", "b", 4]))
    );
    let mut own = document! { "a": { "b": [[1, 2]] } };
    assert!(own.take_last_at(&["a", "b", "0"]).is(2));
    assert_eq!(
        own.splice_at(&["a", "b"], 5, 1, json!([3])),
        Some(json!([]))
    );
    assert_eq!(own, document! { "a": { "b": [[1], 3] } });
    assert!(own.take_first_at(&["c"]).is_undefined());
    let sorted = own.rearrange_at(&["a", "b"], |list| list.reversed());
    assert!(sorted.prop(0).is(3) && own.prop("a").prop("b").prop(0).is(3));
    assert!(Some(json!([])).take_first().is_undefined());
}

#[test]
fn numbers_are_cut_to_32_bits() {
    assert_eq!(imul(2_166_136_261.0, 16_777_619.0), 84_696_351.0);
    assert_eq!(imul(f64::NAN, 3.0), 0.0);
    assert_eq!((clz32(1.0), clz32(0.0), clz32(-1.0)), (31.0, 32.0, 0.0));
    assert_eq!(fround(5.05), 5.050_000_190_734_863);
    assert_eq!(
        [to_int32(4294967301.5), to_int32(-1.9), to_int32("7")],
        [5, -1, 7]
    );
    assert_eq!([to_int32(2147483648.0), to_int32(f64::NAN)], [i32::MIN, 0]);
    assert!(largest(numbers(json!([1, "7", 3]))).is(7) && largest([]).is(f64::NEG_INFINITY));
    assert!(smallest(numbers(json!([1, "x"]))).is_nan());
}

#[test]
fn keys_that_are_indexes_come_first() {
    let object = json!({ "b": 1, "10": 2, "2": { "x": 0, "0": 1 }, "01": 3, "a": 4 });
    assert_eq!(keys(&object), json!(["2", "10", "b", "01", "a"]));
    assert_eq!(values(json!({ "b": 1, "0": 2 })), json!([2, 1]));
    assert_eq!(
        stringify(&object),
        r#"{"2":{"0":1,"x":0},"10":2,"b":1,"01":3,"a":4}"#
    );
}

#[test]
fn texts_are_ordered_like_in_a_dictionary() {
    let sorted = |collator: Collator, texts: &[&str]| {
        let list = json!(texts);
        list.sorted(|one, two| collator.compare(one, two))
    };
    assert_eq!(
        sorted(
            Collator::default(),
            &["z", "B", "ä", "a", "É", "e", "A", "b"]
        ),
        Some(json!(["a", "A", "ä", "b", "B", "e", "É", "z"]))
    );
    assert_eq!(
        sorted(Collator::new("sv"), &["z", "ä", "a"]),
        Some(json!(["a", "z", "ä"]))
    );
    let numeric = Collator::new("en").numeric();
    assert_eq!(
        sorted(numeric, &["item 10", "item 2", "Item 1"]),
        Some(json!(["Item 1", "item 2", "item 10"]))
    );
    let base = Collator::new("de").sensitivity("base");
    assert!(base.compare("Ä", "a") == 0.0);
    let accent = Collator::new("de").sensitivity("accent");
    assert!(accent.compare("A", "a") == 0.0 && accent.compare("ä", "a") > 0.0);
    let case = Collator::new("de").sensitivity("case");
    assert!(case.compare("ä", "a") == 0.0 && case.compare("A", "a") > 0.0);
    assert!("a".locale_compare("B") < 0.0);
    assert!(None::<Value>.locale_compare("B").is_nan());
}

#[test]
fn numbers_are_written_with_other_digits() {
    let texts = [
        (255.0, 16, "ff"),
        (-3.75, 2, "-11.11"),
        (0.1, 3, "0.0022002200220022002200220022002201"),
        (0.5, 36, "0.i"),
        (9007199254740994.0, 3, "1121202011211211122211100012101111"),
        (1e21, 36, "5v1j4f4ds7c000"),
        (1e21, 10, "1e+21"),
    ];
    for (number, radix, text) in texts {
        assert_eq!(in_radix(number, radix), text);
    }
    assert_eq!(in_radix("ff", 36), "ff");
}

#[test]
fn addresses_are_read_and_changed_like_in_a_browser() {
    let mut url = Url::based("/a?x=1&y=ä#h", "https://user:pw@Example.com:443/b/c").unwrap();
    assert_eq!(url.href(), "https://user:pw@example.com/a?x=1&y=%C3%A4#h");
    assert_eq!((url.host(), url.port()), ("example.com".into(), "".into()));
    assert_eq!(
        (url.search(), url.hash()),
        ("?x=1&y=%C3%A4".into(), "#h".into())
    );
    assert!(url.query_param("y").is("ä") && url.query_param("z").to_json() == Some(Value::Null));
    url.set_param("y", "a b&c");
    url.append_param("x", "~!*()'");
    assert_eq!(url.search(), "?x=1&y=a+b%26c&x=%7E%21*%28%29%27");
    url.delete_param("x");
    url.set_hash("");
    url.set_pathname("/n ä?");
    assert_eq!(
        url.to_string(),
        "https://user:pw@example.com/n%20%C3%A4%3F?y=a+b%26c"
    );
    url.set_search("");
    assert_eq!(url.href(), "https://user:pw@example.com/n%20%C3%A4%3F");
    assert!(Url::is_known("https://example.com") && !Url::is_known("/a"));
    assert_eq!(Url::new("/a").unwrap_err().name, "TypeError");
}

#[test]
fn errors_and_statuses_are_made_from_values() {
    let errors = field_errors(json!([
        { "path": "end", "message": "Too early", "label": "End" },
        { "path": "start", "message": "Required" },
    ]));
    assert_eq!(errors.len(), 2);
    assert!(errors[0].label.is_some() && errors[1].path == "start");
    assert_eq!(status_code("404").unwrap().as_u16(), 404);
    assert!(status_code(99).is_err() && status_code(Some("x")).is_err());
    assert_eq!(settled(Ok(None)), json!({ "status": "fulfilled" }));
    let failed = settled(Err(Error::internal("No")));
    assert!(failed.prop("reason").prop("message").is("No"));
    let options: Vec<SelectOption> = list_of(json!(["a", { "label": "B", "value": "b" }, 1]));
    assert_eq!(options.len(), 2);
}

#[test]
fn an_error_can_be_a_value() {
    let mut error = Error::internal("Not saved").with_name("Error");
    error.source = Some(Box::new(std::io::Error::other("no space")));
    let plain = error.error_value();
    assert!(plain.prop("name").is("Error") && plain.prop("message").is("Not saved"));
    assert!(plain.prop("cause").is_undefined() && plain.prop("status").is_undefined());
    error.name = "FileUploadError".into();
    let failed = error.error_value();
    assert!(failed.prop("cause").prop("message").is("no space"));
    let missing = Error::api("Not here", http::StatusCode::NOT_FOUND).error_value();
    assert!(missing.prop("status").is(404) && missing.prop("isPublic").is(true));
    assert!(missing.prop("nothing").is_undefined());
    assert_eq!(None::<Error>.error_value(), None);
}

#[test]
fn parts_of_a_request_are_made_from_values() {
    let context = context_of(document! { "quiet": true });
    assert_eq!(context.get("quiet"), Some(json!(true)));
    let user = user_of(json!({ "id": 3, "collection": "users" }));
    assert!(user.prop("id").is(3));
    assert!(user_of(Value::Null).is_none());
}

#[test]
fn lists_are_sorted_like_in_node_even_without_a_real_order() {
    let list = json!([
        5, 12, 33, 25, 31, 8, 42, 4, 23, 13, 17, 35, 24, 27, 1, 32, 34, 7, 37, 38, 10, 39, 39, 10,
        38, 37, 7, 34, 32, 1, 27, 24, 35, 17, 13, 23, 4, 42, 8, 31
    ]);
    let sorted = |order: &dyn Fn(f64, f64) -> f64| {
        list.sorted(|a, b| order(a.to_number(), b.to_number()))
            .unwrap()
    };
    assert_eq!(
        sorted(&|a, b| (a * 7.0 + b * 12.0) % 5.0 - 2.0),
        json!([
            25, 1, 17, 27, 32, 7, 10, 37, 32, 42, 33, 8, 5, 37, 39, 39, 7, 17, 31, 23, 13, 1, 38,
            38, 13, 12, 42, 4, 8, 10, 35, 31, 4, 24, 34, 34, 24, 23, 27, 35
        ])
    );
    assert_eq!(
        sorted(&|a, b| f64::from(u8::from(a % 4.0 > b % 4.0))),
        json!([
            5, 12, 33, 25, 31, 8, 42, 4, 23, 13, 17, 35, 24, 27, 1, 32, 34, 7, 37, 38, 10, 39, 39,
            10, 38, 37, 7, 34, 32, 1, 27, 24, 35, 17, 13, 23, 4, 42, 8, 31
        ])
    );
    assert_eq!(
        sorted(&|a, _| if a % 3.0 == 0.0 { -1.0 } else { f64::NAN }),
        json!([
            42, 24, 27, 39, 39, 27, 24, 42, 33, 12, 5, 25, 31, 8, 4, 23, 13, 17, 35, 1, 32, 34, 7,
            37, 38, 10, 10, 38, 37, 7, 34, 32, 1, 35, 17, 13, 23, 4, 8, 31
        ])
    );
    let long: Value = (0..500).map(|at| json!([at * 7919 % 13, at])).collect();
    let sorted = long.sorted(|a, b| a.prop(0).to_number() - b.prop(0).to_number());
    let mut known = long.as_array().unwrap().clone();
    known.sort_by_key(|pair| pair[0].as_i64());
    assert_eq!(sorted, Some(known.into()));
}

#[test]
fn settings_are_added_when_a_condition_holds() {
    let names = |is_on: bool, title: Option<&'static str>| {
        Vec::from(["users"])
            .when(is_on, |own| [own, vec!["notes"]].concat())
            .when_some(title, |mut own, title| {
                own.push(title);
                own
            })
    };
    assert_eq!(names(true, Some("posts")), ["users", "notes", "posts"]);
    assert_eq!(names(false, None), ["users"]);
}

#[test]
fn texts_are_searched_and_replaced_by_a_function() {
    assert_eq!("äb?c".found_at(pattern!("[?#]")), 2.0);
    assert_eq!("abc".found_at(pattern!("x")), -1.0);
    let mut seen = Vec::new();
    let text = "a1 b2".replaced_with(pattern!(r"(\w)(\d)", "g"), |found| {
        seen.push(found.group(1).to_text());
        format!("{}{}", found.group(2).to_text(), found.group(1).to_text())
    });
    assert_eq!(text.as_deref(), Some("1a 2b"));
    assert_eq!(seen, ["a", "b"]);
    let text = "a-b-a".replaced_all_with("a", |_| "$&");
    assert_eq!(text.as_deref(), Some("$&-b-$&"));
    let text = "ab".replaced_with(pattern!("b"), |_| None::<Value>);
    assert_eq!(text.as_deref(), Some("aundefined"));
}

#[test]
fn a_callback_of_a_list_can_fail() {
    let list = json!([1, 2, 3]);
    let is_below = |end: i64| {
        move |item: &Value, _: i64| match item.is(9) {
            true => Err(Error::internal("nine")),
            false => Ok(item.is_below(end)),
        }
    };
    assert_eq!(list.try_filter(is_below(3)).unwrap(), Some(json!([1, 2])));
    assert_eq!(list.try_find(is_below(2)).unwrap(), Some(json!(1)));
    assert_eq!(list.try_find(is_below(0)).unwrap(), None);
    assert_eq!(list.try_find_index(is_below(0)).unwrap(), -1);
    assert!(list.try_any(is_below(2)).unwrap() && !list.try_all(is_below(2)).unwrap());
    assert!(json!([]).try_all(is_below(0)).unwrap());
    assert!(json!([1, 9]).try_all(is_below(3)).is_err());
    assert!(json!([1, 9]).try_any(is_below(3)).unwrap());
}

#[test]
fn an_order_can_fail() {
    let order = |one: &Value, two: &Value| match one.is(9) || two.is(9) {
        true => Err(Error::internal("nine")),
        false => Ok(one.to_number() - two.to_number()),
    };
    let sorted = json!([3, 1, 2]).try_sorted(order).unwrap();
    assert_eq!(sorted, Some(json!([1, 2, 3])));
    assert!(json!([3, 9, 2]).try_sorted(order).is_err());
    assert_eq!(json!("a").try_sorted(order).unwrap(), None);
    let by_id = |one: &Document, two: &Document| order(&one["id"], &two["id"]);
    let mut documents = vec![document! { "id": 2 }, document! { "id": 1 }];
    try_sort_documents(&mut documents, by_id).unwrap();
    assert_eq!(documents[0]["id"], 1);
    documents.push(document! { "id": 9 });
    assert!(try_sort_documents(&mut documents, by_id).is_err());
}

#[test]
fn values_tell_their_class() {
    let values = json!([true, 1, "a", [], {}]);
    let names = ["Boolean", "Number", "String", "Array", "Object"];
    let own = values.list().unwrap().iter().map(Js::constructor_name);
    assert!(own.eq(names.map(Some)));
    assert_eq!(json!(null).constructor_name(), None);
    let error = Error::internal("No").with_name("Refused");
    assert_eq!(error.class_name().as_deref(), Some("Refused"));
}
