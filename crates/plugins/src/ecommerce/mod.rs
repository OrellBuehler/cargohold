mod access;
mod collections;
mod currencies;
mod fields;
mod payments;

use cargohold_contracts::{
    Collection, Config, Document, Plugin, Result, Toggle, TypesSchemaArgs, Value, json,
};
use cargohold_js::Js;

pub use access::{AccessFunction, EcommerceAccess, access_and, access_or, conditional};
pub use collections::{
    CartItemMatcherArgs, CartOperation, CartResult, Country, EcommerceCollectionOptions, MergeCart,
    add_item, clear_cart, create_addresses_collection, create_carts_collection,
    create_orders_collection, create_products_collection, create_transactions_collection,
    create_variant_options_collection, create_variant_types_collection, create_variants_collection,
    default_address_fields, default_cart_item_matcher, merge_cart, remove_item, update_item,
};
pub use currencies::{Currencies, Currency};
pub use fields::{amount_field, currency_field, prices_field, status_field, variants_fields};
pub use payments::{
    ConfirmOrderArgs, FinalizeOrder, InitiatePaymentArgs, PaymentAdapter, ProductsValidationArgs,
    StripeAdapterOptions, StripeEventArgs, default_products_validation, stripe_adapter,
};

use crate::{options::options, translations::read_translations};

macro_rules! t {
    ($key:literal) => {
        $crate::translations::translated(concat!("plugin-ecommerce:", $key))
    };
}
use t;

options! {
    pub struct EcommerceOptions {
        access: EcommerceAccess,
        addresses: AddressesOptions,
        carts: Toggle<CartsOptions>,
        currencies: Currencies,
        customers_slug: Option<String>,
        inventory: Option<bool>,
        orders: Toggle<OrdersOptions>,
        payment_methods: Vec<PaymentAdapter>,
        products: Toggle<ProductsOptions>,
        slug_map: Slugs,
        transactions: Toggle<TransactionsOptions>,
    }
}

options! {
    pub struct AddressesOptions {
        address_fields: fn(Vec<cargohold_contracts::Field>) -> Vec<cargohold_contracts::Field>,
        addresses_collection_override: fn(Collection) -> Collection,
        supported_countries: Vec<Country>,
    }
}

options! {
    pub struct CartsOptions {
        allow_guest_carts: Option<bool>,
        cart_item_matcher: fn(CartItemMatcherArgs) -> bool,
        carts_collection_override: fn(Collection) -> Collection,
    }
}

options! {
    pub struct OrdersOptions {
        orders_collection_override: fn(Collection) -> Collection,
    }
}

options! {
    pub struct ProductsOptions {
        products_collection_override: fn(Collection) -> Collection,
        validation: async fn(ProductsValidationArgs) -> (),
        variants: Toggle<VariantsOptions>,
    }
}

options! {
    pub struct TransactionsOptions {
        transactions_collection_override: fn(Collection) -> Collection,
    }
}

options! {
    pub struct VariantsOptions {
        variant_options_collection_override: fn(Collection) -> Collection,
        variant_types_collection_override: fn(Collection) -> Collection,
        variants_collection_override: fn(Collection) -> Collection,
    }
}

macro_rules! toggles {
    ($($options:ident)+) => {
        $(impl From<$options> for Toggle<$options> {
            fn from(options: $options) -> Self {
                Self::Enabled(options)
            }
        })+
    };
}

toggles! { CartsOptions OrdersOptions ProductsOptions TransactionsOptions VariantsOptions }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slugs {
    pub addresses: String,
    pub carts: String,
    pub customers: String,
    pub orders: String,
    pub products: String,
    pub transactions: String,
    pub variant_options: String,
    pub variants: String,
    pub variant_types: String,
}

impl Default for Slugs {
    fn default() -> Self {
        Self {
            addresses: "addresses".into(),
            carts: "carts".into(),
            customers: "users".into(),
            orders: "orders".into(),
            products: "products".into(),
            transactions: "transactions".into(),
            variant_options: "variantOptions".into(),
            variants: "variants".into(),
            variant_types: "variantTypes".into(),
        }
    }
}

fn or_default<T: Clone + Default>(toggle: &Toggle<T>) -> Option<T> {
    match toggle {
        Toggle::Unset => Some(T::default()),
        Toggle::Disabled => None,
        Toggle::Enabled(options) => Some(options.clone()),
    }
}

pub fn ecommerce_plugin(options: EcommerceOptions) -> Plugin {
    Plugin::new(move |config: Config| apply(&options, config)).slug("@payloadcms/plugin-ecommerce")
}

fn apply(options: &EcommerceOptions, mut config: Config) -> Result<Config> {
    options.access.check()?;
    let products = options.products.get();
    let variants = products.and_then(|products| or_default(&products.variants));
    let carts = products.and_then(|_| or_default(&options.carts));
    let mut slugs = options.slug_map.clone();
    if let Some(customers) = &options.customers_slug
        && slugs.customers == Slugs::default().customers
    {
        slugs.customers.clone_from(customers);
    }
    let addresses = &options.addresses;
    let address_fields = match &addresses.address_fields {
        Some(change) => change.call(default_address_fields()),
        None => default_address_fields(),
    };
    let parts = EcommerceCollectionOptions {
        access: options.access.clone(),
        address_fields,
        allow_guest_carts: carts
            .as_ref()
            .and_then(|carts| carts.allow_guest_carts)
            .unwrap_or(true),
        cart_item_matcher: carts
            .as_ref()
            .and_then(|carts| carts.cart_item_matcher.clone()),
        currencies: Some(options.currencies.clone()),
        enable_variants: variants.is_some(),
        inventory: options.inventory,
        payment_methods: options.payment_methods.clone(),
        slugs: slugs.clone(),
        supported_countries: addresses.supported_countries.clone(),
    };

    let mut add = |collection: Collection, change: &Option<Override>| {
        let collection = match change {
            Some(change) => change.call(collection),
            None => collection,
        };
        config.collections.push(collection);
    };
    let change = &addresses.addresses_collection_override;
    add(create_addresses_collection(&parts), change);
    if let Some(own) = &variants {
        let change = &own.variants_collection_override;
        add(create_variants_collection(&parts), change);
        let change = &own.variant_types_collection_override;
        add(create_variant_types_collection(&parts), change);
        let change = &own.variant_options_collection_override;
        add(create_variant_options_collection(&parts), change);
    }
    if let Some(own) = products {
        let change = &own.products_collection_override;
        add(create_products_collection(&parts), change);
    }
    if let Some(own) = &carts {
        let change = &own.carts_collection_override;
        add(create_carts_collection(&parts), change);
    }
    if let Some(own) = or_default(&options.orders) {
        let change = &own.orders_collection_override;
        add(create_orders_collection(&parts), change);
    }
    if let Some(own) = or_default(&options.transactions) {
        let change = &own.transactions_collection_override;
        add(create_transactions_collection(&parts), change);
    }

    for method in &options.payment_methods {
        let payment = payments::Payment {
            currencies: options.currencies.clone(),
            method: method.clone(),
            products_validation: products.and_then(|products| products.validation.clone()),
            slugs: slugs.clone(),
        };
        config.settings.endpoints.extend(payment.endpoints());
    }

    add_translations(&mut config);
    let has_variants = variants.is_some();
    let schema = move |args| add_types(&slugs, has_variants, args);
    let schemas = &mut config.settings.typescript.schema;
    schemas.push(cargohold_contracts::SyncFunction::new(schema));
    Ok(config)
}

type Override = cargohold_contracts::SyncFunction<Collection, Collection>;

fn add_translations(config: &mut Config) {
    const NAME: &str = "plugin-ecommerce";
    let mut texts = read_translations(include_str!("../../translations/ecommerce.json"));
    let i18n = &mut config.settings.i18n;
    let mut languages: Vec<_> = i18n.supported_languages.keys().cloned().collect();
    if languages.is_empty() {
        languages.push("en".into());
    }
    for language in languages {
        let texts = texts
            .get_mut(&language)
            .and_then(|texts| texts.shift_remove(NAME));
        if let Some(texts) = texts {
            let own: &mut Document = i18n.translations.entry(language).or_default();
            own.insert(NAME.into(), texts);
        }
    }
}

fn add_types(slugs: &Slugs, has_variants: bool, args: TypesSchemaArgs) -> Value {
    let variants = [
        ("variantOptions", &slugs.variant_options),
        ("variants", &slugs.variants),
        ("variantTypes", &slugs.variant_types),
    ];
    let collections = [
        ("addresses", &slugs.addresses),
        ("carts", &slugs.carts),
        ("customers", &slugs.customers),
        ("orders", &slugs.orders),
        ("products", &slugs.products),
        ("transactions", &slugs.transactions),
    ];
    let variants = variants.into_iter().filter(|_| has_variants);
    let collections: Vec<_> = collections.into_iter().chain(variants).collect();
    let reference = |slug: &str| json!({ "$ref": format!("#/$defs/{slug}") });
    let properties: Document = collections
        .iter()
        .map(|(name, slug)| ((*name).into(), reference(slug)))
        .collect();
    let required: Vec<_> = collections.iter().map(|(_, slug)| slug).collect();

    let mut schema = args.json_schema;
    if let Some(Value::Array(required)) = schema.get_mut("required") {
        required.push("ecommerce".into());
    }
    schema["properties"]["ecommerce"] = json!({
        "type": "object",
        "additionalProperties": false,
        "description": "Generated by the Payload Ecommerce plugin",
        "properties": {
            "collections": {
                "type": "object",
                "additionalProperties": false,
                "properties": properties,
                "required": required,
            },
        },
        "required": ["collections"],
    });
    schema
}

fn items_of(list: Option<&Value>) -> &[Value] {
    list.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn id_of(relation: Option<&Value>) -> Option<&Value> {
    match relation {
        Some(Value::Object(doc)) => doc.get("id"),
        relation => relation,
    }
}

fn normalize_email(email: impl Js) -> Option<String> {
    let email = email.trimmed()?.to_lowercase();
    (!email.is_empty()).then_some(email)
}
