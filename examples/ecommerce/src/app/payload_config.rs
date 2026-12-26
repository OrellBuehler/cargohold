use std::env;

use cargohold::{
    AdminConfig, ConditionArgs, Config, Cors, Dashboard, DashboardLayout, FieldAdmin, I18n, Label,
    Origins, TypescriptConfig, Widget, WidgetInstance, WidgetWidth, document,
    js::{Js, Prop, When},
    plugins::{
        ecommerce::{
            EcommerceAccess, EcommerceOptions, OrdersOptions, ProductsOptions,
            StripeAdapterOptions, ecommerce_plugin, stripe_adapter,
        },
        form_builder::{FormBuilderOptions, form_builder_plugin},
        seo::{SeoOptions, seo_plugin},
    },
    postgres,
    richtext::{
        bold_feature, indent_feature, italic_feature, lexical, link_feature, ordered_list_feature,
        table_feature, underline_feature, unordered_list_feature,
    },
    text,
};

use crate::app::{
    access::{
        admin_only_field_access, admin_or_published_status, customer_only_field_access, is_admin,
        is_document_owner,
    },
    collections::{categories, media, pages, products, users},
    globals::{footer, header},
    migrations, plugins,
    utilities::get_url,
};

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .components(document! { "beforeLogin": ["@/components/BeforeLogin#BeforeLogin"] })
                .dashboard(
                    Dashboard::new()
                        .widgets([Widget::new(
                            "getting-started",
                            "@/components/GettingStarted#GettingStarted",
                        )
                        .label("Getting Started")
                        .min_width(WidgetWidth::Full)])
                        .default_layout(DashboardLayout::Fixed(vec![
                            WidgetInstance {
                                widget_slug: "welcome".into(),
                                width: WidgetWidth::Full,
                                ..WidgetInstance::default()
                            },
                            WidgetInstance {
                                widget_slug: "getting-started".into(),
                                width: WidgetWidth::Full,
                                ..WidgetInstance::default()
                            },
                            WidgetInstance {
                                widget_slug: "activity".into(),
                                width: WidgetWidth::Full,
                                ..WidgetInstance::default()
                            },
                            WidgetInstance {
                                widget_slug: "collections".into(),
                                width: WidgetWidth::Full,
                                ..WidgetInstance::default()
                            },
                        ])),
                )
                .user("users"),
        )
        .collection(users::users())
        .collection(pages::pages())
        .collection(categories::categories())
        .collection(media::media())
        .cors(Cors {
            origins: Origins::List(
                [get_url::get_server_side_url().string()]
                    .into_iter()
                    .flatten()
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<String>>(),
            ),
            headers: Vec::new(),
        })
        .db(postgres(env::var("DATABASE_URL").unwrap_or_default())
            .migrations(migrations::all())
            .migration_dir("src/app/migrations"))
        .editor(
            lexical()
                .feature(underline_feature())
                .feature(bold_feature())
                .feature(italic_feature())
                .feature(ordered_list_feature())
                .feature(unordered_list_feature())
                .feature(
                    link_feature()
                        .enabled_collections(["pages"])
                        .fields(|args| {
                            let mut fields = args.default_fields;
                            fields.retain(|field| field.name() != Some("url"));
                            fields.push(
                                text("url")
                                    .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                                        !args.data.prop("linkType").is("internal")
                                    }))
                                    .label(Label::new(|i18n: I18n| i18n.t("fields:enterURL")))
                                    .required()
                                    .into(),
                            );
                            fields
                        }),
                )
                .feature(indent_feature())
                .feature(table_feature()),
        )
        .global(header::header())
        .global(footer::footer())
        .plugin(seo_plugin(
            SeoOptions::new().generate_title(plugins::generate_title),
        ))
        .plugin(form_builder_plugin(
            FormBuilderOptions::new()
                .field("payment", false)
                .form_submission_overrides(plugins::form_submissions_overrides)
                .form_overrides(plugins::forms_overrides),
        ))
        .plugin(ecommerce_plugin(
            EcommerceOptions::new()
                .access(
                    EcommerceAccess::new()
                        .admin_only_field_access(admin_only_field_access::admin_only_field_access)
                        .admin_or_published_status(
                            admin_or_published_status::admin_or_published_status,
                        )
                        .customer_only_field_access(
                            customer_only_field_access::customer_only_field_access,
                        )
                        .is_admin(is_admin::is_admin)
                        .is_document_owner(is_document_owner::is_document_owner),
                )
                .customers_slug("users")
                .orders(OrdersOptions::new().orders_collection_override(plugins::orders_overrides))
                .payment_methods([stripe_adapter(
                    StripeAdapterOptions::new()
                        .when_some(env::var("STRIPE_SECRET_KEY").ok(), |options, value| {
                            options.secret_key(value)
                        })
                        .when_some(
                            env::var("STRIPE_WEBHOOKS_SIGNING_SECRET").ok(),
                            |options, value| options.webhook_secret(value),
                        ),
                )])
                .products(
                    ProductsOptions::new()
                        .products_collection_override(products::products_collection),
                ),
        ))
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("web/src/payload-types.ts"))
}
