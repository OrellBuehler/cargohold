use std::sync::LazyLock;

use cargohold::{
    Value,
    js::{Js, Prop, Refinement, Schema, pattern, time_of, zod},
    json,
};

pub fn request_schema() -> &'static Schema {
    static REQUEST_SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "email",
                zod::string().email().message("Please enter a valid email"),
            ),
            (
                "message",
                zod::string()
                    .trim()
                    .min(10)
                    .message("Message is too short")
                    .max(1000),
            ),
            (
                "name",
                zod::string().trim().min(1).message("Name is required"),
            ),
            (
                "phone",
                zod::union([
                    zod::string()
                        .regex(pattern!(r"^\+?[0-9 ]{6,20}$"))
                        .message("Wrong number")
                        .optional(),
                    zod::literal(""),
                ]),
            ),
            (
                "topic",
                zod::one_of(["rooms", "prices", "other"]).default("other"),
            ),
        ])
    });
    &REQUEST_SCHEMA
}

pub fn stay_schema() -> &'static Schema {
    static STAY_SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            ("from", zod::date().coerced()),
            ("guests", zod::number().coerced().int().min(1).max(12)),
            ("notes", zod::string().max(20).nullable().optional()),
            ("to", zod::date().coerced()),
        ])
        .refine(|value: Option<&Value>| time_of(value.prop("to")) > time_of(value.prop("from")))
        .path(["to"])
        .message("Ends before it starts")
    });
    &STAY_SCHEMA
}

pub fn code_schema() -> &'static Schema {
    static CODE_SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([("code", zod::string().min(4)), ("repeat", zod::string())])
            .refine_with(code_schema_refines)
    });
    &CODE_SCHEMA
}

fn code_schema_refines(args: &mut Refinement) {
    if !args.value.prop("code").is(args.value.prop("repeat")) {
        args.add_issue(json!({ "code": "custom", "message": "Not the same", "path": ["repeat"] }));
    }
    if pattern!(r"^\d+$").test(args.value.prop("code")) {
        args.add_issue(json!({ "code": "custom", "message": "Only digits", "path": ["code"] }));
    }
}

pub fn item_schema() -> &'static Schema {
    static ITEM_SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "items",
                zod::array(zod::lazy(item_schema)).max(2).optional(),
            ),
            ("label", zod::string().min(1)),
        ])
    });
    &ITEM_SCHEMA
}

pub fn search_schema() -> &'static Schema {
    static SEARCH_SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "limit",
                zod::number().coerced().int().min(1).max(50).optional(),
            ),
            ("page", zod::number().coerced().int().gt(0).optional()),
            ("q", zod::string().trim().default("")),
            (
                "sort",
                zod::one_of(["name", "-name"]).optional().catch_missing(),
            ),
        ])
    });
    &SEARCH_SCHEMA
}
