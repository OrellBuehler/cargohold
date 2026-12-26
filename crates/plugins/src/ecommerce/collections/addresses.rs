use cargohold_contracts::{
    BeforeChangeArgs, Collection, CollectionAdmin, Document, EntityConfig, Error, Field,
    FieldAccessArgs, Result, group, select, text,
};

use super::{EcommerceCollectionOptions, collection, with_fields};
use crate::ecommerce::{access::FieldAccessFunction, fields::customer_field, t};

const COUNTRIES: [(&str, &str); 40] = [
    ("US", "United States"),
    ("GB", "United Kingdom"),
    ("CA", "Canada"),
    ("AU", "Australia"),
    ("AT", "Austria"),
    ("BE", "Belgium"),
    ("BR", "Brazil"),
    ("BG", "Bulgaria"),
    ("CY", "Cyprus"),
    ("CZ", "Czech Republic"),
    ("DK", "Denmark"),
    ("EE", "Estonia"),
    ("FI", "Finland"),
    ("FR", "France"),
    ("DE", "Germany"),
    ("GR", "Greece"),
    ("HK", "Hong Kong"),
    ("HU", "Hungary"),
    ("IN", "India"),
    ("IE", "Ireland"),
    ("IT", "Italy"),
    ("JP", "Japan"),
    ("LV", "Latvia"),
    ("LT", "Lithuania"),
    ("LU", "Luxembourg"),
    ("MY", "Malaysia"),
    ("MT", "Malta"),
    ("MX", "Mexico"),
    ("NL", "Netherlands"),
    ("NZ", "New Zealand"),
    ("NO", "Norway"),
    ("PL", "Poland"),
    ("PT", "Portugal"),
    ("RO", "Romania"),
    ("SG", "Singapore"),
    ("SK", "Slovakia"),
    ("SI", "Slovenia"),
    ("ES", "Spain"),
    ("SE", "Sweden"),
    ("CH", "Switzerland"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Country {
    pub label: String,
    pub value: String,
}

impl From<(&str, &str)> for Country {
    fn from((value, label): (&str, &str)) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

pub fn default_address_fields() -> Vec<Field> {
    let fields = [
        ("title", t!("addressTitle")),
        ("firstName", t!("addressFirstName")),
        ("lastName", t!("addressLastName")),
        ("company", t!("addressCompany")),
        ("addressLine1", t!("addressLine1")),
        ("addressLine2", t!("addressLine2")),
        ("city", t!("addressCity")),
        ("state", t!("addressState")),
        ("postalCode", t!("addressPostalCode")),
        ("country", t!("addressCountry")),
        ("phone", t!("addressPhone")),
    ];
    let field = |(name, label)| text(name).label(label).into();
    fields.into_iter().map(field).collect()
}

pub fn create_addresses_collection(options: &EcommerceCollectionOptions) -> Collection {
    let access = &options.access;
    let owner = || access.admin_or_owner();
    let customer = access.customer();
    let fields = options
        .address_fields
        .iter()
        .map(|field| match field.name() {
            Some("country") => country_field(&options.supported_countries),
            _ => field.clone(),
        });
    let collection = collection("addresses", t!("address"), t!("addresses"))
        .create_access(access.authenticated())
        .delete_access(owner())
        .read_access(owner())
        .update_access(owner())
        .admin(
            CollectionAdmin::new()
                .description(t!("addressesCollectionDescription"))
                .group("Ecommerce")
                .hidden(true)
                .use_as_title("createdAt"),
        )
        .field(customer_field(&options.slugs.customers))
        .before_change(move |args| set_customer(customer.clone(), args));
    with_fields(collection, fields)
}

pub(in crate::ecommerce) fn address_group(
    name: &str,
    label: cargohold_contracts::Label,
    fields: &[Field],
) -> Option<Field> {
    let group = || group(name).fields(fields.to_vec()).label(label).into();
    (!fields.is_empty()).then(group)
}

fn country_field(supported: &[Country]) -> Field {
    let mut countries = supported.to_vec();
    if countries.is_empty() {
        countries.extend(COUNTRIES.map(Country::from));
    }
    let options = countries
        .iter()
        .map(|country| (country.value.as_str(), country.label.as_str()));
    let field = select("country", options)
        .label(t!("addressCountry"))
        .required();
    match countries.as_slice() {
        [only] => field.default_value(only.value.as_str()).into(),
        _ => field.into(),
    }
}

async fn set_customer(
    is_customer: Option<FieldAccessFunction>,
    args: BeforeChangeArgs,
) -> Result<Option<Document>> {
    let Some(is_customer) = is_customer else {
        return Ok(None);
    };
    let access = FieldAccessArgs {
        req: args.req.clone(),
        entity: EntityConfig::Collection(args.collection.clone()),
        id: None,
        data: Some(args.data.clone().into()),
        doc: args.original_doc.clone(),
        sibling_data: None,
        block_data: None,
    };
    if !is_customer.call(access).await? {
        return Ok(None);
    }
    let Some(id) = args.req.user.as_ref().and_then(|user| user.get("id")) else {
        return Ok(None);
    };
    let mut data = args.data;
    data.insert("customer".into(), id.clone());
    Ok::<_, Error>(Some(data))
}
