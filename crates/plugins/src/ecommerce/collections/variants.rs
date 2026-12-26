use cargohold_contracts::{
    BeforeChangeArgs, Collection, CollectionAdmin, Component, ComponentConfig, Document, Drafts,
    FieldAdmin, FieldComponents, FindById, Join, Joins, Label, Result, Select, ValidateArgs,
    Validity, document, field, join, relationship, text,
};
use cargohold_js::{Js, Prop};
use cargohold_local_api::LocalApi;
use indexmap::IndexMap;

use super::{EcommerceCollectionOptions, collection};
use crate::ecommerce::{
    fields::{in_sidebar, inventory_field, prices_field},
    items_of, t,
};

pub fn create_variants_collection(options: &EcommerceCollectionOptions) -> Collection {
    let access = &options.access;
    let slugs = &options.slugs;
    let (products, variant_options) = (slugs.products.clone(), slugs.variant_options.clone());
    let selector = FieldComponents {
        field: Some(Component::from(ComponentConfig {
            path: "@payloadcms/plugin-ecommerce/rsc#VariantOptionsSelector".into(),
            ..ComponentConfig::default()
        })),
        ..FieldComponents::default()
    };
    let title = "Used for administrative purposes, not shown to customers. \
                 This is populated by default.";
    let mut collection = collection("variants", t!("variant"), t!("variants"))
        .create_access(access.admin())
        .delete_access(access.admin())
        .read_access(access.admin_or_published())
        .update_access(access.admin())
        .admin(
            CollectionAdmin::new()
                .description(t!("variantsCollectionDescription"))
                .group(Label::Hidden)
                .use_as_title("title"),
        )
        .field(text("title").admin(FieldAdmin::new().description(title)))
        .field(
            relationship("product", products.as_str())
                .admin(in_sidebar().read_only(true))
                .required(),
        )
        .field(
            relationship("options", variant_options.as_str())
                .admin(FieldAdmin::new().components(selector))
                .custom(document! {
                    "productsSlug": products,
                    "variantTypesSlug": slugs.variant_types,
                })
                .has_many(true)
                .label("Variant options")
                .required()
                .validate({
                    let products = products.clone();
                    move |args| validate_options(products.clone(), args)
                }),
        )
        .before_change(move |args| set_title(products.clone(), variant_options.clone(), args))
        .trash(true)
        .drafts(Drafts::new().autosave(true));
    if options.has_inventory() {
        collection = collection.field(inventory_field());
    }
    match &options.currencies {
        Some(currencies) if !currencies.supported_currencies.is_empty() => {
            collection.field(prices_field(currencies, None))
        }
        _ => collection,
    }
}

pub fn create_variant_types_collection(options: &EcommerceCollectionOptions) -> Collection {
    let slug = options.slugs.variant_options.as_str();
    let mut choices = join("options", slug, "variantType").max_depth(2);
    choices.kind.orderable = true;
    public_collection(
        options,
        "variantTypes",
        t!("variantType"),
        t!("variantTypes"),
    )
    .field(text("label").required())
    .field(text("name").required())
    .field(choices)
}

pub fn create_variant_options_collection(options: &EcommerceCollectionOptions) -> Collection {
    let slug = options.slugs.variant_types.as_str();
    let value = "should be defaulted or dynamic based on label";
    public_collection(
        options,
        "variantOptions",
        t!("variantOption"),
        t!("variantOptions"),
    )
    .field(
        relationship("variantType", slug)
            .admin(FieldAdmin::new().read_only(true))
            .required(),
    )
    .field(text("label").required())
    .field(
        text("value")
            .admin(FieldAdmin::new().description(value))
            .required(),
    )
}

fn public_collection(
    options: &EcommerceCollectionOptions,
    slug: &str,
    singular: Label,
    plural: Label,
) -> Collection {
    let access = &options.access;
    collection(slug, singular, plural)
        .create_access(access.admin())
        .delete_access(access.admin())
        .read_access(access.public())
        .update_access(access.admin())
        .admin(
            CollectionAdmin::new()
                .group(Label::Hidden)
                .use_as_title("label"),
        )
        .trash(true)
}

async fn set_title(
    products_slug: String,
    options_slug: String,
    args: BeforeChangeArgs,
) -> Result<Option<Document>> {
    let options = args.data.prop("options");
    if options.length().unwrap_or_default() == 0 {
        return Ok(None);
    }
    let cms = &args.req.cms;
    let product = FindById::new(products_slug, args.data.prop("product").to_id())
        .depth(0)
        .override_access(true)
        .select(Select::include(["title", "variantTypes"]));
    let product = cms.find_by_id(product).await?;
    let mut titles = vec![product.prop("title").string()];
    let text = options.string().unwrap_or_default();
    let letters = text.chars();
    let letters: Vec<_> = letters.map(|letter| letter.to_string().into()).collect();
    for option in items_of(options).iter().chain(&letters) {
        let option = FindById::new(options_slug.as_str(), option.to_id())
            .depth(0)
            .override_access(true)
            .select(Select::include(["label"]));
        titles.push(cms.find_by_id(option).await?.prop("label").string());
    }
    let titles: Vec<_> = titles
        .into_iter()
        .flatten()
        .filter(|title| !title.is_empty())
        .collect();
    let mut data = args.data;
    data.insert("title".into(), titles.join(" — ").into());
    Ok(Some(data))
}

async fn validate_options(products_slug: String, args: ValidateArgs) -> Result<Validity> {
    let invalid = |key: &str| Ok(Validity::Invalid(args.req.t(&format!("ecommerce:{key}"))));
    let count = args.value.length().unwrap_or_default();
    if count == 0 {
        return invalid("variantOptionsRequired");
    }
    let product = args.data.prop("product");
    if !product.is_truthy() {
        return invalid("productRequired");
    }
    let mut filter = field("deletedAt").exists(false);
    if let Some(id) = args.data.prop("id").filter(|id| id.is_truthy()) {
        filter = filter.and(field("id").not_equals(id.clone()));
    }
    let variants = Join {
        filter: Some(filter),
        ..Join::default()
    };
    let product = FindById::new(products_slug, product.to_id())
        .depth(1)
        .joins(Joins::Paths(IndexMap::from([(
            "variants".into(),
            Some(variants),
        )])))
        .override_access(true)
        .select(Select::include(["variants", "variantTypes"]))
        .user(args.req.user.clone());
    let product = args.req.cms.find_by_id(product).await?;
    let types = product.prop("variantTypes").list().map_or(0, Vec::len);
    if count < types {
        return invalid("variantOptionsRequiredAll");
    }
    let is_same = |variant: &cargohold_contracts::Value| {
        let options = items_of(variant.prop("options"));
        options.len() == count && options.iter().all(|option| args.value.includes(option))
    };
    let variants = items_of(product.prop("variants").prop("docs"));
    if variants.iter().any(is_same) {
        return invalid("variantOptionsAlreadyExists");
    }
    Ok(Validity::Valid)
}
