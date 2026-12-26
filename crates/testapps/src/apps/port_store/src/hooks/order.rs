use std::env;

use cargohold::{
    AfterChangeArgs, BeforeChangeArgs, BeforeValidateArgs, Document, EmailMessage, Entity, Error,
    Find, FindById, I18n, LocalApi, Operation, Result, UpdateById, Value, document, field,
    js::{
        Append, Assign, Js, Prop, add, addresses, field_errors, get_full_year, largest, log,
        now_ms, run, run_async, smallest, time_of, to_fixed,
    },
    json,
};
use http::StatusCode;

use crate::apps::port_store::src::utilities::price;

pub async fn assign_number(args: BeforeValidateArgs) -> Result<Option<Document>> {
    if args.operation != Operation::Create {
        return Ok(Some(args.data));
    }
    let year = get_full_year(now_ms());
    let last = args
        .req
        .cms
        .find(
            Find::new("orders")
                .limit(1)
                .sort("-number")
                .filter(field("number").like(format!("{}-", year.to_text())))
                .req(&args.req),
        )
        .await?;
    let previous = last.docs.first().prop("number").cloned();
    let next = if previous.is_truthy() {
        (previous.split("-").prop(1).to_number() + 1.0).to_json()
    } else {
        Some(json!(1))
    };
    Ok(Some(args.data.with(
        "number",
        format!(
            "{}-{}",
            year.to_text(),
            next.to_text().pad_start(5, "0").to_text()
        ),
    )))
}

pub async fn price_order(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let lines = {
        let mut items = Vec::new();
        for line in args
            .data
            .prop("lines")
            .defined_or(json!([]))
            .list()
            .into_iter()
            .flatten()
        {
            let id = if line.prop("product").type_of() == "object" {
                line.prop("product").prop("id").cloned()
            } else {
                line.prop("product").cloned()
            };
            let product = args
                .req
                .cms
                .find_by_id(
                    FindById::new("products", id.to_id())
                        .depth(0)
                        .req(&args.req),
                )
                .await?;
            if product.prop("stock").is_below(line.prop("quantity")) {
                return Err(Error::api(
                    format!("{} is sold out", product.prop("title").to_text()),
                    StatusCode::CONFLICT,
                ));
            }
            items.push(Value::from(
                Document::new()
                    .with_all(line)
                    .with("product", &id)
                    .with("unitPrice", product.prop("price")),
            ));
        }
        Value::Array(items)
    };
    let totals = run(|| {
        let rate = price::tax_rates()
            .prop(&args.data.prop("country").defined_or("CH").to_text())
            .defined_or(8.1);
        let subtotal = run(|| {
            let mut sum: Option<Value> = Some(json!(0));
            for item in lines.list().into_iter().flatten() {
                sum = run(|| {
                    Some(add(
                        &sum,
                        item.prop("quantity").to_number()
                            * item.prop("unitPrice").defined_or(0).to_number(),
                    ))
                });
            }
            sum
        });
        let mut reduction: Option<Value> = Some(json!(0));
        if args.data.prop("discount").is_truthy() {
            reduction = if args.data.prop("discount").prop("type").is("percent") {
                ((subtotal.to_number() * args.data.prop("discount").prop("value").to_number())
                    / 100.0)
                    .to_json()
            } else {
                smallest([
                    args.data.prop("discount").prop("value").to_number(),
                    subtotal.to_number(),
                ])
                .to_json()
            };
        }
        let net = subtotal.to_number() - reduction.to_number();
        let tax = (net * rate.to_number()) / 100.0;
        Some(Value::from(
            Document::new()
                .with("subtotal", &subtotal)
                .with("reduction", &reduction)
                .with("net", net)
                .with("tax", to_fixed(tax, 2).to_number())
                .with("total", (((net + tax) * 20.0) + 0.5).floor() / 20.0),
        ))
    });
    if totals.prop("total").to_number() < 0.0 {
        return Err(
            Error::api("A total cannot be negative", StatusCode::BAD_REQUEST)
                .with_name("PriceError"),
        );
    }
    Ok(Some(
        args.data.with("lines", &lines).with_all(&totals).with(
            "previousTotal",
            args.original_doc.prop("total").defined_or(Value::Null),
        ),
    ))
}

pub async fn reduce_stock(args: AfterChangeArgs) -> Result<Option<Document>> {
    if args.req.context.get("skipStock").is_truthy() {
        return Ok(Some(args.doc));
    }
    let is_paid =
        args.doc.prop("status").is("paid") && !args.previous_doc.prop("status").is("paid");
    if args.operation == Operation::Update && is_paid {
        for item in args.doc.prop("lines").list().into_iter().flatten() {
            let id = if item.prop("product").type_of() == "string" {
                item.prop("product").cloned()
            } else {
                item.prop("product").prop("id").cloned()
            };
            let source = args
                .req
                .cms
                .find_by_id(FindById::new("products", id.to_id()).req(&args.req))
                .await?;
            args.req
                .cms
                .update_by_id(
                    UpdateById::new(
                        "products",
                        id.to_id(),
                        Document::new().with(
                            "stock",
                            largest([
                                0.0,
                                (source.prop("stock").to_number()
                                    - item.prop("quantity").to_number()),
                            ]),
                        ),
                    )
                    .context(document! { "skipStock": true })
                    .req(&args.req),
                )
                .await?;
        }
        if let Err(error) = run_async(async {
            args.req
                .cms
                .send_email(EmailMessage {
                    from: env::var("EMAIL_FROM").ok().string(),
                    ..EmailMessage::default()
                        .to(addresses(args.doc.prop("email")))
                        .subject(format!("Order {}", args.doc.prop("number").to_text()))
                        .html(format!(
                            "\n          <h1>Thank you, {}!</h1>\n          <ul>\n            \
        {}\n          </ul>\n        ",
                            args.doc.prop("name").to_text(),
                            args.doc
                                .prop("lines")
                                .list()
                                .map(|items| items
                                    .iter()
                                    .map(|line| Some(Value::from(format!(
                                        "<li>{} x {}</li>",
                                        line.prop("quantity").to_text(),
                                        line.prop("title").to_text()
                                    ))))
                                    .collect::<Value>())
                                .join("")
                                .to_text()
                        ))
                })
                .await?;
            Ok(())
        })
        .await
        {
            log::error(format!(
                "No email for order {}: {}",
                args.doc.prop("number").to_text(),
                error
            ));
        }
    }
    Ok(Some(args.doc))
}

pub fn check_dates(args: BeforeValidateArgs) -> Result<Option<Document>> {
    let mut errors: Option<Value> = Some(json!([]));
    if args.data.prop("deliveryDate").is_truthy()
        && time_of(args.data.prop("deliveryDate")) < now_ms()
    {
        errors.append(json!({ "path": "deliveryDate", "message": "Must be in the future" }));
    }
    if args.data.prop("lines").is_truthy() && args.data.prop("lines").length().to_number() > 50.0 {
        errors.append(json!({ "path": "lines", "message": "At most 50 lines" }));
    }
    if errors.length().to_number() > 0.0 {
        return Err(Error::validation(
            &I18n::default(),
            Some(Entity::Collection("orders")),
            None,
            field_errors(&errors),
        ));
    }
    Ok(Some(args.data))
}
