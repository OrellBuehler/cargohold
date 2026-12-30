use std::sync::LazyLock;

use cargohold::{
    BeforeChangeArgs, Document, Error, Result, Value,
    http::StatusCode,
    js::{
        Assign, ErrorPart, Js, Parsed, Prop, Refinement, Schema, Set, ZodError, add,
        get_utc_full_year, iso_date, join_lists, parse_int, pattern, run, time_of, without, zod,
    },
    json,
};

fn schemas() -> &'static Schema {
    static SCHEMAS: LazyLock<Schema> = LazyLock::new(|| {
        zod::union([
            zod::string(),
            zod::number(),
            zod::boolean(),
            zod::null(),
            zod::array(zod::lazy(schemas)),
            zod::record(zod::string(), zod::lazy(schemas)),
        ])
    });
    &SCHEMAS
}

fn texts() -> &'static Value {
    static TEXTS: LazyLock<Value> = LazyLock::new(|| {
        json!([
            "a@b.co",
            "Hello  World",
            " trim me ",
            "",
            "x",
            "12",
            "2026-03-28",
            "2026-02-30",
            "2026-03-28T10:11:12.000Z",
            "2026-03-28T10:11:12+02:00",
            "10:11:12",
            "P3D",
            "https://example.com/path?x=1",
            "http://localhost:3000",
            "ftp://files.example.com",
            "mailto:a@b.co",
            "550e8400-e29b-41d4-a716-446655440000",
            "9f1c2f64-5717-4562-b3fc-2c963f66afa6",
            "cjld2cjxh0000qzrmn831i7rn",
            "tz4a98xxat96iws9zmbrgj3a",
            "01ARZ3NDEKTSV4RRFFQ69G5FAV",
            "V1StGXR8_Z5jdHi6B-myT",
            "192.168.0.1",
            "+41791234567",
            "🙂",
            "true",
            "zürich",
        ])
    });
    &TEXTS
}

fn others() -> &'static Value {
    static OTHERS: LazyLock<Value> = LazyLock::new(|| {
        json!([
            0,
            1,
            -1,
            2.5,
            10,
            100,
            1e+21,
            0.3,
            true,
            false,
            null,
            [],
            [1],
            {},
            { "a": 1 },
            ["a", 2, null],
        ])
    });
    &OTHERS
}

fn contact() -> &'static Schema {
    static CONTACT: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "name",
                zod::string().min(2).message("Name is too short").max(40),
            ),
            ("email", zod::string().email().message("Invalid email")),
            ("age", zod::number().int().gt(0).optional()),
            (
                "topic",
                zod::one_of(["sales", "support"]).default("support"),
            ),
            (
                "tags",
                zod::array(zod::string().trim().min(1)).max(3).optional(),
            ),
            (
                "address",
                zod::object([
                    ("city", zod::string()),
                    (
                        "zip",
                        zod::string()
                            .regex(pattern!(r"^\d{4}$"))
                            .message("Four digits"),
                    ),
                ])
                .nullable()
                .optional(),
            ),
            ("terms", zod::literal(true).message("Accept the terms")),
        ])
    });
    &CONTACT
}

fn contacts() -> &'static Value {
    static CONTACTS: LazyLock<Value> = LazyLock::new(|| {
        json!([
            { "name": "Ada", "email": "ada@example.com", "terms": true },
            {
                "name": "A",
                "email": "ada",
                "terms": false,
                "age": -2.5,
                "topic": "other",
                "extra": 1,
            },
            {
                "name": "Ada",
                "email": "ada@example.com",
                "terms": true,
                "tags": [" a ", "", "b", "c"],
                "address": { "city": "Bern", "zip": "30" },
            },
            {
                "name": "Ada",
                "email": "ada@example.com",
                "terms": true,
                "tags": "a",
                "address": null,
                "age": "3",
            },
            { "name": 5, "terms": "yes", "address": { "zip": "3000" } },
            null,
            "text",
            [],
        ])
    });
    &CONTACTS
}

fn plain_string() -> &'static Schema {
    static PLAIN_STRING: LazyLock<Schema> = LazyLock::new(zod::string);
    &PLAIN_STRING
}

fn plain_number() -> &'static Schema {
    static PLAIN_NUMBER: LazyLock<Schema> = LazyLock::new(zod::number);
    &PLAIN_NUMBER
}

fn plain_boolean() -> &'static Schema {
    static PLAIN_BOOLEAN: LazyLock<Schema> = LazyLock::new(zod::boolean);
    &PLAIN_BOOLEAN
}

fn plain_date() -> &'static Schema {
    static PLAIN_DATE: LazyLock<Schema> = LazyLock::new(|| zod::string().date());
    &PLAIN_DATE
}

fn plain_time() -> &'static Schema {
    static PLAIN_TIME: LazyLock<Schema> = LazyLock::new(|| zod::string().time());
    &PLAIN_TIME
}

fn plain_datetime() -> &'static Schema {
    static PLAIN_DATETIME: LazyLock<Schema> = LazyLock::new(|| zod::string().datetime());
    &PLAIN_DATETIME
}

fn plain_offset() -> &'static Schema {
    static PLAIN_OFFSET: LazyLock<Schema> = LazyLock::new(|| {
        zod::string().format("datetime", pattern!(r"^(?:(?:\d\d[2468][048]|\d\d[13579][26]|\d\d0[48]|[02468][048]00|[13579][26]00)-02-29|\d{4}-(?:(?:0[13578]|1[02])-(?:0[1-9]|[12]\d|3[01])|(?:0[469]|11)-(?:0[1-9]|[12]\d|30)|(?:02)-(?:0[1-9]|1\d|2[0-8])))T(?:(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z|([+-](?:[01]\d|2[0-3]):[0-5]\d)))$"))
    });
    &PLAIN_OFFSET
}

fn signup() -> &'static Schema {
    static SIGNUP: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("password", zod::string().min(8)),
            ("confirm", zod::string()),
            ("username", zod::string().optional()),
        ])
        .refine(|value: Option<&Value>| value.prop("password").is(value.prop("confirm")))
        .path(["confirm"])
        .message("Passwords do not match")
    });
    &SIGNUP
}

fn shape() -> &'static Schema {
    static SHAPE: LazyLock<Schema> = LazyLock::new(|| {
        zod::discriminated_union(
            "type",
            [
                zod::object([("type", zod::literal("circle")), ("radius", zod::number())]),
                zod::object([
                    ("type", zod::literal("square")),
                    ("side", zod::number().min(1)),
                ]),
            ],
        )
    });
    &SHAPE
}

fn shapes() -> &'static Value {
    static SHAPES: LazyLock<Value> = LazyLock::new(|| {
        json!([
            { "type": "circle", "radius": 3 },
            { "type": "square", "side": 0 },
            { "type": "square" },
            { "type": "line" },
            {},
            3,
        ])
    });
    &SHAPES
}

fn settings() -> &'static Schema {
    static SETTINGS: LazyLock<Schema> = LazyLock::new(|| {
        zod::record(
            zod::string().min(2),
            zod::union([zod::string(), zod::number().multiple_of(0.1), zod::null()]),
        )
    });
    &SETTINGS
}

fn point_2() -> &'static Schema {
    static POINT_2: LazyLock<Schema> =
        LazyLock::new(|| zod::tuple([zod::number(), zod::number()]).rest(zod::string()));
    &POINT_2
}

fn strict() -> &'static Schema {
    static STRICT: LazyLock<Schema> =
        LazyLock::new(|| zod::object([("a", zod::number())]).strict());
    &STRICT
}

fn loose() -> &'static Schema {
    static LOOSE: LazyLock<Schema> = LazyLock::new(|| zod::object([("a", zod::number())]).loose());
    &LOOSE
}

fn checked() -> &'static Schema {
    static CHECKED: LazyLock<Schema> =
        LazyLock::new(|| zod::object([("a", zod::number())]).catchall(zod::string()));
    &CHECKED
}

fn both() -> &'static Schema {
    static BOTH: LazyLock<Schema> = LazyLock::new(|| {
        zod::intersection(
            zod::object([("a", zod::number())]),
            zod::object([("b", zod::string())]),
        )
    });
    &BOTH
}

fn either() -> &'static Schema {
    static EITHER: LazyLock<Schema> = LazyLock::new(|| {
        zod::union([
            zod::union([zod::string(), zod::number()]),
            zod::array(zod::boolean()),
        ])
    });
    &EITHER
}

fn amount() -> &'static Schema {
    static AMOUNT: LazyLock<Schema> = LazyLock::new(|| zod::number().coerced().min(0).max(100));
    &AMOUNT
}

fn event() -> &'static Schema {
    static EVENT: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("title", zod::string()),
            ("start", zod::date().coerced()),
            ("end", zod::date().coerced().optional()),
            (
                "created",
                zod::string()
                    .transform(|value: Option<&Value>| iso_date(time_of(value)).to_json())
                    .optional(),
            ),
        ])
    });
    &EVENT
}

fn range() -> &'static Schema {
    static RANGE: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("title", zod::string()),
            ("start", zod::date().coerced()),
            ("end", zod::date().coerced().optional()),
            (
                "created",
                zod::string()
                    .transform(|value: Option<&Value>| iso_date(time_of(value)).to_json())
                    .optional(),
            ),
        ])
        .refine(|value: Option<&Value>| {
            !value.prop("end").is_truthy()
                || time_of(value.prop("end")) > time_of(value.prop("start"))
        })
        .message("Ends before it starts")
    });
    &RANGE
}

fn events() -> &'static Value {
    static EVENTS: LazyLock<Value> = LazyLock::new(|| {
        json!([
            {
                "title": "a",
                "start": "2026-03-28",
                "end": "2026-03-29T10:00:00Z",
            },
            { "title": "b", "start": "2026-03-28", "end": "2026-03-27" },
            { "title": "c", "start": "never" },
            { "title": "d", "start": 0, "created": "2025-01-01" },
            { "title": "e" },
        ])
    });
    &EVENTS
}

fn numbers_above() -> &'static Schema {
    static NUMBERS_ABOVE: LazyLock<Schema> = LazyLock::new(|| zod::number().gt(1).lt(10));
    &NUMBERS_ABOVE
}

fn numbers_even() -> &'static Schema {
    static NUMBERS_EVEN: LazyLock<Schema> = LazyLock::new(|| zod::number().multiple_of(2));
    &NUMBERS_EVEN
}

fn numbers_int() -> &'static Schema {
    static NUMBERS_INT: LazyLock<Schema> = LazyLock::new(|| zod::number().int());
    &NUMBERS_INT
}

fn numbers_negative() -> &'static Schema {
    static NUMBERS_NEGATIVE: LazyLock<Schema> = LazyLock::new(|| zod::number().lt(0));
    &NUMBERS_NEGATIVE
}

fn numbers_within() -> &'static Schema {
    static NUMBERS_WITHIN: LazyLock<Schema> = LazyLock::new(|| {
        zod::number()
            .min(0.3)
            .message("too small")
            .max(2.5)
            .message("too large")
    });
    &NUMBERS_WITHIN
}

fn passwords() -> &'static Schema {
    static PASSWORDS: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("confirm", zod::string()),
            ("password", zod::string().min(8)),
        ])
        .refine_with(passwords_refines)
        .refine(|value: Option<&Value>| !value.prop("password").is("secret-1"))
        .message("Too well known")
    });
    &PASSWORDS
}

fn passwords_refines(args: &mut Refinement) {
    if !args.value.prop("confirm").is(args.value.prop("password")) {
        args.add_issue(json!({
            "code": "custom",
            "message": "Passwords do not match",
            "path": ["confirm"],
        }));
    }
    if pattern!(r"^(.)\1+$").test(args.value.prop("password")) {
        args.add_issue(json!("Only one letter"));
    }
}

fn parsed() -> &'static Schema {
    static PARSED: LazyLock<Schema> = LazyLock::new(|| zod::string().transform_with(parsed_change));
    &PARSED
}

fn parsed_change(args: &mut Refinement) -> Option<Value> {
    let number = parse_int(args.value, 10);
    if number.is_nan() {
        args.add_issue(json!(Some(Value::from(
            Document::new().with("code", "custom").with(
                "message",
                format!("{} is not a number", args.value.to_text())
            )
        ))));
        return None;
    }
    number.to_json()
}

fn pushed() -> &'static Schema {
    static PUSHED: LazyLock<Schema> = LazyLock::new(|| {
        zod::string()
            .coerced()
            .refine_with(pushed_pushes)
            .refine_with(pushed_pushes_2)
    });
    &PUSHED
}

fn pushed_pushes(args: &mut Refinement) {
    if args.value.length().to_number() > 2.0 {
        args.push_issue(json!(Some(Value::from(
            Document::new()
                .with("code", "too_big")
                .with("input", args.value)
                .with("maximum", 2)
                .with("origin", "string")
        ))));
    }
}

fn pushed_pushes_2(args: &mut Refinement) {
    if args.value.starts_with("a") {
        args.push_issue(json!(Some(Value::from(
            Document::new()
                .with("code", "custom")
                .with("input", args.value)
                .with("message", "Starts with a")
        ))));
    }
}

fn split() -> &'static Schema {
    static SPLIT: LazyLock<Schema> =
        LazyLock::new(|| zod::preprocess_with(split_change, zod::array(zod::string().min(1))));
    &SPLIT
}

fn split_change(args: &mut Refinement) -> Option<Value> {
    if args.value.type_of() != "string" {
        args.add_issue(json!({ "code": "custom", "message": "Not a text" }));
        return args.value.cloned();
    }
    args.value.split(",").list().map(|items| {
        items
            .iter()
            .map(|part| part.trimmed().to_json())
            .collect::<Value>()
    })
}

fn category() -> &'static Schema {
    static CATEGORY: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("children", zod::array(zod::lazy(category)).optional()),
            ("name", zod::string()),
        ])
    });
    &CATEGORY
}

fn menu() -> &'static Schema {
    static MENU: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("label", zod::string().min(1)),
            ("items", zod::array(zod::lazy(menu)).optional()),
        ])
    });
    &MENU
}

fn file() -> &'static Schema {
    static FILE: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "category",
                zod::object([
                    ("children", zod::array(zod::lazy(category)).optional()),
                    ("name", zod::string()),
                ]),
            ),
            (
                "values",
                zod::union([
                    zod::string(),
                    zod::number(),
                    zod::boolean(),
                    zod::null(),
                    zod::array(zod::lazy(schemas)),
                    zod::record(zod::string(), zod::lazy(schemas)),
                ]),
            ),
        ])
    });
    &FILE
}

fn cart() -> &'static Schema {
    static CART: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "items",
                zod::array(zod::object([
                    ("id", zod::string()),
                    ("price", zod::number()),
                ])),
            ),
            ("limit", zod::number()),
        ])
        .refine_with(cart_refines)
        .refine(|value: Option<&Value>| value.prop("items").length().to_number() > 0.0)
        .message("Empty")
    });
    &CART
}

fn cart_refines(args: &mut Refinement) {
    let mut seen = Set::default();
    for (item, index) in args
        .value
        .prop("items")
        .list()
        .into_iter()
        .flatten()
        .zip(0i64..)
    {
        if seen.contains(item.prop("id")) {
            args.add_issue(json!(Some(Value::from(
                Document::new()
                    .with("code", "custom")
                    .with("fatal", true)
                    .with("message", "Twice")
                    .with("path", json!(["items", index, "id"]))
            ))));
        }
        seen.add(item.prop("id"));
    }
    let total = run(|| {
        let mut sum: Option<Value> = Some(json!(0));
        for item_2 in args.value.prop("items").list().into_iter().flatten() {
            sum = run(|| Some(add(&sum, item_2.prop("price"))));
        }
        sum
    });
    if total.is_above(args.value.prop("limit")) {
        args.add_issue(json!(Some(Value::from(
            Document::new()
                .with("code", "too_big")
                .with("inclusive", true)
                .with("maximum", args.value.prop("limit"))
                .with("origin", "number")
        ))));
    }
}

fn profile() -> &'static Schema {
    static PROFILE: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "birthday",
                zod::date()
                    .coerced()
                    .min(time_of("1900-01-01T00:00:00.000Z"))
                    .message("Too old")
                    .max(time_of("2020-01-01T00:00:00.000Z")),
            ),
            (
                "code",
                zod::string()
                    .message("Code is needed")
                    .trim()
                    .to_lower_case()
                    .of_length(4),
            ),
            (
                "email",
                zod::union([zod::string().email(), zod::literal("")]),
            ),
            ("level", zod::one_of([json!(1), json!("high")])),
            (
                "links",
                zod::array(zod::union([
                    zod::string().url(),
                    zod::object([("label", zod::string()), ("url", zod::string().url())]),
                ]))
                .min(1),
            ),
            (
                "nested",
                zod::object([("list", zod::array(zod::object([("on", zod::boolean())])))])
                    .prefault(json!({ "list": [{ "on": true }] })),
            ),
            (
                "nickname",
                zod::string()
                    .min(1)
                    .message("Empty")
                    .abort()
                    .regex(pattern!("^[a-z]+$"))
                    .optional(),
            ),
            (
                "size",
                zod::one_of([json!("s"), json!("m"), json!(1), json!(null)]),
            ),
        ])
        .transform(profile_change)
    });
    &PROFILE
}

fn profile_change(value: Option<&Value>) -> Option<Value> {
    let rest = without(value, &["code", "email"]);
    Some(Value::from(
        Document::new()
            .with_all(&rest)
            .with("contact", value.prop("email").truthy_or("none"))
            .with("id", format!("#{}", value.prop("code").to_text())),
    ))
}

fn profiles() -> &'static Value {
    static PROFILES: LazyLock<Value> = LazyLock::new(|| {
        json!([
            {
                "birthday": "1990-05-06",
                "code": " ABCD ",
                "email": "",
                "level": 1,
                "links": [
                    "https://a.example",
                    { "label": "b", "url": "https://b.example" },
                ],
                "nickname": "ada",
                "size": null,
            },
            {
                "birthday": "1890-05-06",
                "code": "abcde",
                "email": "nobody",
                "level": "low",
                "links": [],
                "nested": { "list": [{ "on": "yes" }, { "on": true }, 3] },
                "nickname": "",
                "size": 2,
            },
            {
                "birthday": "2021-01-01T00:00:00Z",
                "email": "a@b.co",
                "level": "high",
                "links": ["a", { "label": "c" }, 4],
                "nickname": "A1",
            },
            {
                "birthday": null,
                "code": null,
                "links": null,
                "nested": null,
                "size": "s",
            },
        ])
    });
    &PROFILES
}

fn slot() -> &'static Schema {
    static SLOT: LazyLock<Schema> = LazyLock::new(|| {
        zod::discriminated_union(
            "kind",
            [
                zod::object([
                    ("kind", zod::one_of(["day", "week"])),
                    ("days", zod::number().max(7)),
                ]),
                zod::object([
                    ("kind", zod::one_of(["hour", "minute"])),
                    ("length", zod::number()),
                ])
                .strict(),
                zod::discriminated_union(
                    "unit",
                    [
                        zod::object([("kind", zod::literal("other")), ("unit", zod::literal("m"))]),
                        zod::object([
                            ("kind", zod::literal("other")),
                            ("unit", zod::literal("km")),
                            ("far", zod::boolean()),
                        ]),
                    ],
                ),
            ],
        )
        .message("Unknown slot")
    });
    &SLOT
}

fn slots() -> &'static Value {
    static SLOTS: LazyLock<Value> = LazyLock::new(|| {
        json!([
            { "kind": "week", "days": 8 },
            { "kind": "minute", "length": 5, "more": 1 },
            { "kind": "other", "unit": "km" },
            { "kind": "other", "unit": "cm" },
            { "kind": "year" },
            "day",
        ])
    });
    &SLOTS
}

fn failed(error: Option<&Error>) -> Option<Value> {
    Some(Value::from(
        Document::new()
            .with("issues", error.issues())
            .with(
                "message",
                error.as_ref().map(|error| error.message.as_str()),
            )
            .with("name", error.as_ref().map(|error| &*error.name)),
    ))
}

fn outcome(result: &Parsed) -> Option<Value> {
    if result.success {
        Some(Value::from(Document::new().with("data", &result.data)))
    } else {
        Some(Value::from(
            Document::new().with("issues", result.error.issues()),
        ))
    }
}

fn check(schema: &Schema, value: Option<&Value>) -> Option<Value> {
    let result = schema.safe_parse(value);
    if result.success {
        return Some(Value::from(
            Document::new().with("ok", true).with("value", &result.data),
        ));
    }
    Some(Value::from(
        Document::new()
            .with("errors", result.error.prettify_error())
            .with("ok", false),
    ))
}

fn check_2(schema: &Schema, value: &Document) -> Option<Value> {
    let result = schema.safe_parse(value);
    if result.success {
        return Some(Value::from(
            Document::new().with("ok", true).with("value", &result.data),
        ));
    }
    Some(Value::from(
        Document::new()
            .with("errors", result.error.prettify_error())
            .with("ok", false),
    ))
}

pub fn schemas_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign("results", {
        let mut items = Vec::new();
        for value in contacts().list().into_iter().flatten() {
            let result = contact().safe_parse(value);
            if !result.success {
                items.push(Value::from(
                    Document::new()
                        .with("error", result.error.error_json())
                        .with("flat", result.error.flatten_error())
                        .with(
                            "message",
                            result.error.as_ref().map(|error| error.message.as_str()),
                        ),
                ));
                continue;
            }
            items.push(result.data.clone().unwrap_or_default());
        }
        Value::Array(items)
    });
    Some(args.data)
}

pub fn schemas_before_change_2(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let source = contact().safe_parse(&args.data);
    if !source.success {
        return Err(Error::api(
            source.error.issues().prop(0).prop("message").to_text(),
            StatusCode::BAD_REQUEST,
        )
        .with_data(
            source
                .error
                .flatten_error()
                .prop("fieldErrors")
                .cloned()
                .unwrap_or_default(),
        ));
    }
    args.data.assign("name", source.data.prop("name"));
    Ok(Some(args.data))
}

pub fn schemas_before_change_3(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    if let Err(error) = run(|| -> Result<_> {
        let source = contact().parse(&args.data)?;
        args.data.assign(
            "label",
            format!(
                "{} <{}>",
                source.prop("name").to_text(),
                source.prop("email").to_text()
            ),
        );
        Ok(())
    }) {
        if error.is("ZodError") {
            args.data.assign(
                "errors",
                error.issues().list().map(|items| {
                    items
                        .iter()
                        .map(|issue| {
                            Some(Value::from(format!(
                                "{}: {}",
                                issue.prop("path").join(".").to_text(),
                                issue.prop("message").to_text()
                            )))
                        })
                        .collect::<Value>()
                }),
            );
        } else {
            return Err(error);
        }
    }
    Ok(Some(args.data))
}

pub fn schemas_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    if let Err(error) = run(|| -> Result<_> {
        contact().parse(contacts().prop(1))?;
        Ok(())
    }) {
        if error.is("ZodError") {
            args.data.assign("tree", error.treeify_error());
            args.data.assign("pretty", error.prettify_error());
            args.data.assign("flat", error.flatten_error());
            args.data.assign("nested", error.format_error());
        }
    }
    Some(args.data)
}

pub fn schemas_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "results",
        join_lists([texts().to_json(), others().to_json()])
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|value| outcome(&plain_string().safe_parse(value)))
                    .collect::<Value>()
            }),
    );
    args.data.assign(
        "numbers",
        join_lists([texts().to_json(), others().to_json()])
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|value| Some(Value::from(plain_number().safe_parse(value).success)))
                    .collect::<Value>()
            }),
    );
    args.data.assign(
        "booleans",
        others().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&plain_boolean().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "dates",
        texts().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&plain_date().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "times",
        texts().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&plain_time().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "datetimes",
        texts().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&plain_datetime().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "offsets",
        texts().list().map(|items| {
            items
                .iter()
                .map(|value| Some(Value::from(plain_offset().safe_parse(value).success)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign("results", {
        let mut items = Vec::new();
        for value in texts().list().into_iter().flatten() {
            let result = schema().safe_parse(
                Document::new()
                    .with("cuid", value)
                    .with("cuid2", value)
                    .with("duration", value)
                    .with("e164", value)
                    .with("email", value)
                    .with("emoji", value)
                    .with("guid", value)
                    .with("ipv4", value)
                    .with("nanoid", value)
                    .with("ulid", value)
                    .with("url", value)
                    .with("uuid", value)
                    .with("uuidv4", value),
            );
            items.push(outcome(&result).unwrap_or_default());
        }
        Value::Array(items)
    });
    Some(args.data)
}

fn schema() -> &'static Schema {
    static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("cuid", zod::string().cuid().optional()),
            ("cuid2", zod::string().cuid2().optional()),
            ("duration", zod::string().duration().optional()),
            ("e164", zod::string().e164().optional()),
            (
                "email",
                zod::string()
                    .message("no mail")
                    .email()
                    .message("no mail")
                    .optional(),
            ),
            ("emoji", zod::string().emoji().optional()),
            ("guid", zod::string().guid().optional()),
            ("ipv4", zod::string().ipv4().optional()),
            ("nanoid", zod::string().nanoid().optional()),
            ("ulid", zod::string().ulid().optional()),
            ("url", zod::string().url().optional()),
            ("uuid", zod::string().uuid().optional()),
            (
                "uuidv4",
                zod::string()
                    .message("no id")
                    .uuidv4()
                    .message("no id")
                    .optional(),
            ),
        ])
    });
    &SCHEMA
}

pub fn schemas_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "web",
        texts().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&schema_2().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "files",
        texts().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&schema_3().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

fn schema_2() -> &'static Schema {
    static SCHEMA_2: LazyLock<Schema> = LazyLock::new(|| {
        zod::string()
            .url()
            .host(pattern!(r"^example\.com$"))
            .protocol(pattern!("^https?$"))
    });
    &SCHEMA_2
}

fn schema_3() -> &'static Schema {
    static SCHEMA_3: LazyLock<Schema> = LazyLock::new(|| {
        zod::string()
            .min(3)
            .starting_with("http")
            .message("starts wrong")
            .ending_with("0")
            .including("local")
            .to_upper_case()
    });
    &SCHEMA_3
}

pub fn schemas_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "above",
        others().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&numbers_above().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "even",
        others().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&numbers_even().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "int",
        others().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&numbers_int().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "negative",
        others().list().map(|items| {
            items
                .iter()
                .map(|value| Some(Value::from(numbers_negative().safe_parse(value).success)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "within",
        others().list().map(|items| {
            items
                .iter()
                .map(|value| {
                    run(|| {
                        let result = numbers_within().safe_parse(value);
                        if result.success {
                            return Some(Value::from(
                                Document::new().with("ok", true).with("value", &result.data),
                            ));
                        }
                        Some(Value::from(
                            Document::new()
                                .with("errors", result.error.prettify_error())
                                .with("ok", false),
                        ))
                    })
                })
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_10(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    args.data.assign(
        "amounts",
        join_lists([texts().to_json(), others().to_json()])
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|value| outcome(&amount().safe_parse(value)))
                    .collect::<Value>()
            }),
    );
    args.data.assign("flags", {
        let mut items = Vec::new();
        for value in join_lists([texts().to_json(), others().to_json()])
            .list()
            .into_iter()
            .flatten()
        {
            items.push(schema_4().parse(value)?.unwrap_or_default());
        }
        Value::Array(items)
    });
    args.data.assign(
        "words",
        others().list().map(|items| {
            items
                .iter()
                .map(|value_2| check(schema_5(), Some(value_2)))
                .collect::<Value>()
        }),
    );
    Ok(Some(args.data))
}

fn schema_4() -> &'static Schema {
    static SCHEMA_4: LazyLock<Schema> = LazyLock::new(|| zod::boolean().coerced());
    &SCHEMA_4
}

fn schema_5() -> &'static Schema {
    static SCHEMA_5: LazyLock<Schema> = LazyLock::new(|| zod::string().coerced());
    &SCHEMA_5
}

pub fn schemas_before_change_11(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "results",
        json!([
            { "password": "secret", "confirm": "secret" },
            { "password": "long secret", "confirm": "long secre" },
            {
                "password": "long secret",
                "confirm": "long secret",
                "username": "ada",
            },
            { "password": 5, "confirm": 5 },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&signup().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_12(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "shapes",
        shapes().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&shape().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "either",
        others().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&either().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_13(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "settings",
        json!([
            { "ab": 1, "cd": "x", "ef": null },
            { "a": 1 },
            { "ab": true },
            { "ab": 0.25 },
            5,
            [],
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&settings().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "points",
        json!([[1, 2], [1], [1, 2, "a", "b"], [1, 2, 3], ["a"], {}])
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|value| outcome(&point_2().safe_parse(value)))
                    .collect::<Value>()
            }),
    );
    Some(args.data)
}

pub fn schemas_before_change_14(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "strict",
        json!([
            { "a": 1 },
            { "a": 1, "b": "x" },
            { "a": 1, "b": 2, "c": 3 },
            { "b": "x" },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&strict().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "loose",
        json!([
            { "a": 1 },
            { "a": 1, "b": "x" },
            { "a": 1, "b": 2, "c": 3 },
            { "b": "x" },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&loose().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "checked",
        json!([
            { "a": 1 },
            { "a": 1, "b": "x" },
            { "a": 1, "b": 2, "c": 3 },
            { "b": "x" },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&checked().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "both",
        json!([
            { "a": 1 },
            { "a": 1, "b": "x" },
            { "a": 1, "b": 2, "c": 3 },
            { "b": "x" },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&both().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "picked",
        json!([
            { "a": 1 },
            { "a": 1, "b": "x" },
            { "a": 1, "b": 2, "c": 3 },
            { "b": "x" },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| {
                    both()
                        .safe_parse(Document::new().with_all(value).with("b", "y"))
                        .data
                })
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_15(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "events",
        events().list().map(|items| {
            items
                .iter()
                .map(|value| {
                    run(|| {
                        let result = event().safe_parse(value);
                        if result.success {
                            Some(Value::from(Document::new().with("data", &result.data)))
                        } else {
                            Some(Value::from(
                                Document::new().with("issues", result.error.issues()),
                            ))
                        }
                    })
                })
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "ranges",
        events().list().map(|items| {
            items
                .iter()
                .map(|value| {
                    run(|| {
                        let result = range().safe_parse(value);
                        if result.success {
                            Some(Value::from(Document::new().with("data", &result.data)))
                        } else {
                            Some(Value::from(
                                Document::new().with("issues", result.error.issues()),
                            ))
                        }
                    })
                })
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_16(mut args: BeforeChangeArgs) -> Option<Document> {
    let result = event().safe_parse(
        Document::new()
            .with("title", args.data.prop("name"))
            .with("start", args.data.prop("start"))
            .with("end", args.data.prop("end")),
    );
    if result.success {
        args.data.assign(
            "year",
            get_utc_full_year(time_of(result.data.prop("start"))),
        );
        args.data.assign("title", result.data.prop("title"));
        args.data.assign("at", time_of(result.data.prop("start")));
        args.data
            .assign("iso", iso_date(time_of(result.data.prop("start"))));
        args.data.assign("event", &result.data);
        args.data
            .assign("hasEnd", result.data.prop("end").is_truthy());
    }
    Some(args.data)
}

pub fn schemas_before_change_17(mut args: BeforeChangeArgs) -> Option<Document> {
    let result = schema_6().safe_parse(args.data.prop("items"));
    args.data.assign(
        "items",
        if result.success {
            result.data.clone()
        } else {
            result.error.issues().cloned()
        },
    );
    Some(args.data)
}

fn schema_6() -> &'static Schema {
    static SCHEMA_6: LazyLock<Schema> = LazyLock::new(|| {
        zod::array(zod::object([
            ("id", zod::union([zod::string(), zod::number()])),
            (
                "name",
                zod::string()
                    .transform(|value: Option<&Value>| value.trimmed().upper_case().to_json()),
            ),
            ("price", zod::number().min(0).catch(0)),
            ("quantity", zod::number().default(1)),
            ("slug", zod::string().nullable().default(json!(null))),
        ]))
        .min(1)
        .message("Add an item")
        .max(2)
    });
    &SCHEMA_6
}

pub fn schemas_before_change_18(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = json!([
        outcome(
            &schema_7().safe_parse(
                Document::new()
                    .with("limit", "")
                    .with("name", args.data.prop("name"))
            )
        ),
        outcome(&schema_7().safe_parse(json!({ "limit": "5", "name": "xy", "page": "1" }))),
        check(
            schema_7(),
            Some(&json!({ "limit": "a", "page": "7", "name": "y" }))
        )
    ]);
    args.data.assign("results", value);
    Some(args.data)
}

fn schema_7() -> &'static Schema {
    static SCHEMA_7: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "limit",
                zod::preprocess(
                    |value: Option<&Value>| if value.is("") { None } else { value.cloned() },
                    zod::number().coerced().default(10),
                ),
            ),
            (
                "name",
                zod::string()
                    .refine(|value: Option<&Value>| value.length().to_number() > 1.0)
                    .message_by(|issue: &Value| {
                        Some(format!("No name: {}", issue.prop("input").to_text()))
                    })
                    .refine(|value: Option<&Value>| !value.includes("x"))
                    .message("No x"),
            ),
            (
                "page",
                zod::string()
                    .transform(|value: Option<&Value>| value.to_number().to_json())
                    .pipe(zod::number().min(2))
                    .optional(),
            ),
        ])
    });
    &SCHEMA_7
}

pub fn schemas_before_change_19(mut args: BeforeChangeArgs) -> Option<Document> {
    let partial = schema_8().safe_parse(
        Document::new()
            .with("name", args.data.prop("name"))
            .with("note", "n")
            .with("tags", args.data.prop("tags")),
    );
    args.data.assign(
        "partial",
        if partial.success {
            partial.data.clone()
        } else {
            partial.error.prettify_error().to_json()
        },
    );
    let value = schema_9().safe_parse(args.data.prop("name")).success;
    args.data.assign("keys", value);
    let value = check_2(schema_10(), &args.data);
    args.data.assign("picked", value);
    Some(args.data)
}

fn schema_8() -> &'static Schema {
    static SCHEMA_8: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "name",
                zod::string()
                    .min(2)
                    .message("Name is too short")
                    .max(40)
                    .optional(),
            ),
            (
                "email",
                zod::string().email().message("Invalid email").optional(),
            ),
            ("age", zod::number().int().gt(0).optional().optional()),
            (
                "topic",
                zod::one_of(["sales", "support"])
                    .default("support")
                    .optional(),
            ),
            (
                "tags",
                zod::array(zod::string().trim().min(1))
                    .max(3)
                    .optional()
                    .optional(),
            ),
            (
                "address",
                zod::object([
                    ("city", zod::string()),
                    (
                        "zip",
                        zod::string()
                            .regex(pattern!(r"^\d{4}$"))
                            .message("Four digits"),
                    ),
                ])
                .nullable()
                .optional()
                .optional(),
            ),
            ("note", zod::string().optional()),
        ])
    });
    &SCHEMA_8
}

fn schema_10() -> &'static Schema {
    static SCHEMA_10: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "email",
                zod::string().email().message("Invalid email").nonoptional(),
            ),
            (
                "name",
                zod::string()
                    .min(2)
                    .message("Name is too short")
                    .max(40)
                    .nonoptional(),
            ),
        ])
    });
    &SCHEMA_10
}

fn schema_9() -> &'static Schema {
    static SCHEMA_9: LazyLock<Schema> = LazyLock::new(|| {
        zod::one_of(["name", "email", "age", "topic", "tags", "address", "terms"])
    });
    &SCHEMA_9
}

pub fn schemas_before_change_20(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let result = schema_11().safe_parse(args.data.prop("tags"));
    if !result.success {
        args.data.assign("failed", failed(result.error.as_ref()));
        return Err(result.error.unwrap_or_else(|| Error::internal("undefined")));
    }
    Ok(Some(args.data))
}

fn schema_11() -> &'static Schema {
    static SCHEMA_11: LazyLock<Schema> =
        LazyLock::new(|| zod::array(zod::string()).of_length(5).nullable());
    &SCHEMA_11
}

pub fn schemas_before_change_21(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let parsed = schema_12().parse(&args.data)?;
    Ok(Some(
        args.data
            .with_all(&parsed)
            .with("vat", parsed.prop("vat").defined_or(1)),
    ))
}

fn schema_12() -> &'static Schema {
    static SCHEMA_12: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("name", zod::string().min(1)),
            ("vat", zod::number().optional()),
        ])
    });
    &SCHEMA_12
}

pub fn schemas_before_change_22(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "profiles",
        profiles().list().map(|items| {
            items
                .iter()
                .map(|value| {
                    run(|| {
                        let result = profile().safe_parse(value);
                        if result.success {
                            return Some(Value::from(
                                Document::new().with("ok", true).with("value", &result.data),
                            ));
                        }
                        Some(Value::from(
                            Document::new()
                                .with("errors", result.error.prettify_error())
                                .with("ok", false),
                        ))
                    })
                })
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_23(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "slots",
        slots().list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&slot().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "pretty",
        slots().list().map(|items| {
            items
                .iter()
                .map(|value| {
                    run(|| {
                        let result = slot().safe_parse(value);
                        if result.success {
                            return Some(Value::from(
                                Document::new().with("ok", true).with("value", &result.data),
                            ));
                        }
                        Some(Value::from(
                            Document::new()
                                .with("errors", result.error.prettify_error())
                                .with("ok", false),
                        ))
                    })
                })
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_24(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "rights",
        json!([
            { "read": true },
            { "read": true, "write": false },
            { "read": 1, "other": true },
            {},
            null,
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&schema_13().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "some",
        json!([
            { "read": true },
            { "read": true, "write": false },
            { "read": 1, "other": true },
            {},
            null,
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&schema_14().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

fn schema_13() -> &'static Schema {
    static SCHEMA_13: LazyLock<Schema> =
        LazyLock::new(|| zod::record(zod::one_of(["read", "write"]), zod::boolean()));
    &SCHEMA_13
}

fn schema_14() -> &'static Schema {
    static SCHEMA_14: LazyLock<Schema> =
        LazyLock::new(|| zod::partial_record(zod::one_of(["read", "write"]), zod::boolean()));
    &SCHEMA_14
}

pub fn schemas_before_change_25(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "kinds",
        json!([
            schema_15()
                .safe_parse(json!({ "caught": 1, "nullable": null, "sure": "a" }))
                .data,
            schema_15()
                .safe_parse(
                    json!({ "caught": { "a": 1 }, "never": 1, "nothing": 2, "nullable": "1" })
                )
                .error
                .treeify_error(),
            outcome(
                &schema_15().safe_parse(
                    Document::new()
                        .with("any", 1)
                        .with("caught", json!({ "a": 1 }))
                        .with("nullable", 1)
                        .with("sure", None::<Value>)
                        .with("unknown", json!([]))
                )
            )
        ]),
    );
    Some(args.data)
}

fn schema_15() -> &'static Schema {
    static SCHEMA_15: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("any", zod::any()),
            (
                "caught",
                zod::object([("a", zod::number())]).catch(json!({ "a": 0 })),
            ),
            ("never", zod::never().optional()),
            ("nothing", zod::undefined()),
            ("nullable", zod::number().nullable()),
            (
                "sure",
                zod::string()
                    .optional()
                    .nonoptional()
                    .message("Say something"),
            ),
            ("unknown", zod::any()),
        ])
    });
    &SCHEMA_15
}

pub fn schemas_before_change_26(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "trips",
        json!([
            { "from": "a", "stops": ["b"], "to": "c" },
            { "from": "a", "stops": ["a", "b"], "to": "a" },
            { "from": "a", "stops": ["b", "c"], "to": "d" },
            { "from": "", "stops": ["b", "c", "d"], "to": "" },
            { "from": "a", "stops": "b" },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&schema_16().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign("trees", {
        let mut items = Vec::new();
        for value in json!([
            { "from": "a", "stops": ["b"], "to": "c" },
            { "from": "a", "stops": ["a", "b"], "to": "a" },
            { "from": "a", "stops": ["b", "c"], "to": "d" },
            { "from": "", "stops": ["b", "c", "d"], "to": "" },
            { "from": "a", "stops": "b" },
        ])
        .list()
        .into_iter()
        .flatten()
        {
            let source = schema_16().safe_parse(value);
            items.push(
                (if source.error.is_some() {
                    source.error.treeify_error()
                } else {
                    Some(Value::Null)
                })
                .unwrap_or_default(),
            );
        }
        Value::Array(items)
    });
    Some(args.data)
}

fn schema_16() -> &'static Schema {
    static SCHEMA_16: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("from", zod::string().min(1)),
            ("stops", zod::array(zod::string()).max(2)),
            ("to", zod::string().min(1)),
        ])
        .refine(|value: Option<&Value>| !value.prop("from").is(value.prop("to")))
        .path(["to"])
        .message("Same place")
        .refine(|value: Option<&Value>| !value.prop("stops").includes(value.prop("to")))
        .message("Stops at the end")
        .abort()
        .refine(|value: Option<&Value>| value.prop("stops").length().to_number() < 2.0)
        .message("Too many")
        .transform(|value: Option<&Value>| {
            join_lists([
                Some(json!([value.prop("from").cloned()])),
                value.prop("stops").cloned(),
                Some(json!([value.prop("to").cloned()])),
            ])
            .join(" - ")
            .to_json()
        })
    });
    &SCHEMA_16
}

pub fn schemas_before_change_27(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "merged",
        json!([
            { "a": 2, "b": { "c": "c" } },
            { "a": 1, "b": {} },
            { "b": { "c": "c", "d": 1 } },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&schema_17().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

fn schema_17() -> &'static Schema {
    static SCHEMA_17: LazyLock<Schema> = LazyLock::new(|| {
        zod::intersection(
            zod::object([
                ("a", zod::number()),
                ("b", zod::object([("c", zod::string())])),
            ]),
            zod::object([
                ("a", zod::number().min(2)),
                ("b", zod::object([("d", zod::string().default("d"))])),
            ]),
        )
    });
    &SCHEMA_17
}

pub fn schemas_before_change_28(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "passwords",
        json!([
            { "confirm": "secret-1", "password": "secret-1" },
            { "confirm": "secret-2", "password": "secret-1" },
            { "confirm": "", "password": "short" },
            { "password": "aaaaaaaaaaaa", "confirm": "aaaaaaaaaaaa" },
            {},
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&passwords().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "pretty",
        json!([
            { "confirm": "secret-1", "password": "secret-1" },
            { "confirm": "secret-2", "password": "secret-1" },
            { "confirm": "", "password": "short" },
            { "password": "aaaaaaaaaaaa", "confirm": "aaaaaaaaaaaa" },
            {},
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| {
                    run(|| {
                        let result = passwords().safe_parse(value);
                        if result.success {
                            return Some(Value::from(
                                Document::new().with("ok", true).with("value", &result.data),
                            ));
                        }
                        Some(Value::from(
                            Document::new()
                                .with("errors", result.error.prettify_error())
                                .with("ok", false),
                        ))
                    })
                })
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_29(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "numbers",
        json!(["12", "abc", "-3", "0x1f", 7, ""])
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|value| outcome(&parsed().safe_parse(value)))
                    .collect::<Value>()
            }),
    );
    args.data.assign(
        "pushed",
        json!(["12", "abc", "-3", "0x1f", 7, ""])
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|value| outcome(&pushed().safe_parse(value)))
                    .collect::<Value>()
            }),
    );
    args.data.assign(
        "split",
        json!(["a, b", "a,,b", "", 3, ["x"]]).list().map(|items| {
            items
                .iter()
                .map(|value| outcome(&split().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_30(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "trees",
        json!([
            { "name": "a" },
            {
                "children": [
                    { "name": "b" },
                    { "children": [{ "name": "c" }], "name": "d" },
                ],
                "name": "a",
            },
            {
                "children": [{ "name": "b" }, { "children": [{ "name": 3 }, {}] }],
                "name": "a",
            },
            { "children": "none", "name": "a" },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&category().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "menus",
        json!([
            { "name": "a" },
            {
                "children": [
                    { "name": "b" },
                    { "children": [{ "name": "c" }], "name": "d" },
                ],
                "name": "a",
            },
            {
                "children": [{ "name": "b" }, { "children": [{ "name": 3 }, {}] }],
                "name": "a",
            },
            { "children": "none", "name": "a" },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    outcome(
                        &menu().safe_parse(
                            Document::new()
                                .with("items", item.prop("children"))
                                .with("label", item.prop("name")),
                        ),
                    )
                })
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "nested",
        json!([
            {
                "items": [{ "label": "x", "items": [{ "label": "y" }] }],
                "label": "m",
            },
            {
                "items": [{ "label": "x", "items": [{ "label": "" }] }],
                "label": "m",
            },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&menu().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "files",
        json!([
            {
                "category": { "name": "a" },
                "values": { "a": [1, { "b": "c" }] },
            },
            {
                "category": { "name": "a", "children": [{}] },
                "values": [[[]], { "a": null }],
            },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&file().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn schemas_before_change_31(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "queries",
        json!([
            {},
            { "page": "x", "sort": "y" },
            { "page": "3", "sort": "-name" },
            { "page": null },
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|value| outcome(&schema_18().safe_parse(value)))
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

fn schema_18() -> &'static Schema {
    static SCHEMA_18: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("page", zod::number().coerced().optional().catch_missing()),
            ("sort", zod::one_of(["name", "-name"]).catch("name")),
        ])
    });
    &SCHEMA_18
}

pub fn schemas_before_change_32(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "carts",
        json!([
            [{ "id": "a", "price": 3 }, { "id": "b", "price": 4 }],
            [
                { "id": "a", "price": 3 },
                { "id": "a", "price": 4 },
                { "id": "a", "price": 5 },
            ],
            [{ "id": "a", "price": 300 }],
            [],
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|list| {
                    outcome(
                        &cart().safe_parse(Document::new().with("items", list).with("limit", 100)),
                    )
                })
                .collect::<Value>()
        }),
    );
    Some(args.data)
}
