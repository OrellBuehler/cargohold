use std::sync::LazyLock;

use cargohold::{
    Access, Auth, Block, BlockAdmin, Collection, CollectionAdmin, CollectionVersions, Component,
    ConditionArgs, FieldAdmin, FieldComponents, FieldHookArgs, FieldOperation, FilterOptions,
    FilterOptionsArgs, Upload, ValidateArgs, Validity, Value, array, checkbox, code, date,
    document, email, field,
    js::{Js, Prop},
    json, now_iso, number, relationship, rich_text,
    richtext::{blocks_feature, code_converter, html_field, lexical},
    select, text,
};

use crate::apps::port_store::{access, endpoints, hooks::order, utilities::slug};

fn statuses() -> &'static Value {
    static STATUSES: LazyLock<Value> = LazyLock::new(|| {
        json!([
            { "value": "open", "label": "Open", "next": ["paid", "cancelled"] },
            { "value": "paid", "label": "Paid", "next": ["sent"] },
            { "value": "sent", "label": "Sent", "next": [] },
            { "value": "cancelled", "label": "Cancelled", "next": [] },
        ])
    });
    &STATUSES
}

pub fn users() -> Collection {
    Collection::new("users")
        .auth(Auth::new().token_expiration(7200))
        .create_access(access::is_admin)
        .delete_access(access::is_admin)
        .read_access(access::is_admin_or_self)
        .update_access(access::is_admin_or_self)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .field(
            select(
                "role",
                [("user", "user"), ("editor", "editor"), ("admin", "admin")],
            )
            .default_value("user")
            .update_access(access::is_admin_field),
        )
        .field(select("roles", ["admin", "editor", "user"]).has_many(true))
        .field(text("firstName"))
        .field(text("lastName"))
        .field(
            text("fullName")
                .virtual_field()
                .after_read(full_name_after_read),
        )
}

fn full_name_after_read(args: FieldHookArgs) -> Option<Value> {
    json!([
        args.sibling_data.prop("firstName").cloned(),
        args.sibling_data.prop("lastName").cloned()
    ])
    .list()
    .map(|items| {
        items
            .iter()
            .filter(|item| item.is_truthy())
            .cloned()
            .collect::<Value>()
    })
    .join(" ")
    .to_json()
}

fn code_block() -> Block {
    Block::new("Code")
        .admin(
            BlockAdmin::new()
                .components([(
                    "Block".to_string(),
                    Component::with_props(
                        "@payloadcms/richtext-lexical/client#CodeBlockBlockComponent",
                        document! { "languages": { "sh": "Shell" } },
                    ),
                )])
                .jsx("@payloadcms/richtext-lexical/client#codeConverterClient"),
        )
        .field(
            select("language", [("sh", "Shell")])
                .admin(FieldAdmin::new().hidden(true))
                .default_value("sh"),
        )
        .field(
            code("code")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some(Component::with_props(
                        "@payloadcms/richtext-lexical/client#CodeComponent",
                        document! { "defaultLanguage": "sh", "languages": { "sh": "Shell" } },
                    )),
                    ..FieldComponents::default()
                }))
                .label(""),
        )
        .jsx(code_converter())
}

pub fn products() -> Collection {
    Collection::new("products")
        .read_access(access::published_only)
        .create_access(access::is_editor)
        .update_access(access::is_editor)
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required())
        .field(
            text("slug")
                .index()
                .before_validate(slug::slug_before_validate),
        )
        .field(rich_text("manual").editor(lexical().features_with(|args| {
            let mut features = args.default_features;
            features.push(blocks_feature().block(code_block()).into());
            features
        })))
        .field(html_field("manualHtml", "manual").store_in_db(true))
        .field(number("price").min(0).validate(|args: ValidateArgs| {
            if args.sibling_data.prop("isFree").is_truthy() || args.value.to_number() > 0.0 {
                Validity::Valid
            } else {
                Validity::from("A price is required")
            }
        }))
        .field(checkbox("isFree"))
        .field(
            number("stock")
                .default_value(0)
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    !args.sibling_data.prop("isFree").is_truthy()
                })),
        )
        .field(number("views").admin(FieldAdmin::new().read_only(true)))
        .field(date("publishedAt").before_change(|args: FieldHookArgs| {
            if args.sibling_data.prop("_status").is("published") && !args.value.is_truthy() {
                Some(Value::from(now_iso()))
            } else {
                args.value
            }
        }))
        .field(
            relationship("related", "products")
                .has_many(true)
                .filter_options(FilterOptions::function(|args: FilterOptionsArgs| {
                    Access::Where(field("id").not_in(json!([args.id.to_json()])))
                })),
        )
}

pub fn orders() -> Collection {
    Collection::new("orders")
        .read_access(access::by_organization)
        .delete_access(|_| false)
        .endpoint(endpoints::cancel())
        .endpoint(endpoints::stats())
        .before_validate(order::assign_number)
        .before_validate(order::check_dates)
        .before_change(order::price_order)
        .after_change(order::reduce_stock)
        .field(
            text("number")
                .unique()
                .admin(FieldAdmin::new().read_only(true)),
        )
        .field(
            select(
                "status",
                [
                    ("open", "Open"),
                    ("paid", "Paid"),
                    ("sent", "Sent"),
                    ("cancelled", "Cancelled"),
                ],
            )
            .default_value("open")
            .validate(status_validate),
        )
        .field(relationship("organization", "organizations"))
        .field(checkbox("archived"))
        .field(email("email"))
        .field(text("country"))
        .field(date("deliveryDate"))
        .field(
            array("lines")
                .field(relationship("product", "products"))
                .field(text("title"))
                .field(number("quantity"))
                .field(number("unitPrice")),
        )
        .field(number("total"))
}

fn status_validate(args: ValidateArgs) -> Validity {
    if args.operation != Some(FieldOperation::Update)
        || !args.previous_value.is_truthy()
        || args.value.is(&args.previous_value)
    {
        return Validity::Valid;
    }
    let current = statuses()
        .list()
        .and_then(|items| {
            items
                .iter()
                .find(|status| status.prop("value").is(&args.previous_value))
        })
        .cloned();
    if current.prop("next").includes(&args.value) {
        return Validity::Valid;
    }
    Validity::from(format!(
        "An order cannot go from {} to {}",
        current.prop("label").to_text(),
        statuses()
            .list()
            .and_then(|items| items
                .iter()
                .find(|status| status.prop("value").is(&args.value)))
            .prop("label")
            .defined_or(&args.value)
            .to_text()
    ))
}

pub fn memberships() -> Collection {
    Collection::new("memberships")
        .field(relationship("user", "users"))
        .field(relationship("organization", "organizations"))
        .field(select("status", ["active", "invited"]))
}

pub fn images() -> Collection {
    Collection::new("images")
        .read_access(|_| true)
        .field(text("alt"))
        .upload(true)
}

pub fn downloads() -> Collection {
    Collection::new("downloads").upload(Upload::new().mime_types(["application/pdf"]))
}
