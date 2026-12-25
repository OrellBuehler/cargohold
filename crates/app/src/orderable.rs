use std::collections::{BTreeMap, HashSet};

use cargohold_contracts::{Collection, Result, Settings, Sort};
use cargohold_fields::{OrderFields, order_field, set_order};
use cargohold_ops_write::reorder_endpoint;

use crate::{
    fields::{FieldSanitizer, Place, Shared},
    joins::OrderableJoin,
};

const ORDER: &str = "_order";

pub(crate) fn add(
    settings: &mut Settings,
    collections: &mut [Collection],
    joins: Vec<OrderableJoin>,
    shared: &Shared,
) -> Result<()> {
    let mut lists: BTreeMap<String, OrderFields> = BTreeMap::new();
    for collection in collections.iter_mut().filter(|one| one.orderable) {
        collection.default_sort.get_or_insert(Sort::from(ORDER));
        lists.insert(collection.slug.clone(), vec![(ORDER.into(), None)]);
    }
    for join in joins {
        lists
            .entry(join.collection)
            .or_default()
            .push((join.field_name, Some(join.on)));
    }
    if lists.is_empty() {
        return Ok(());
    }
    let sanitizer = FieldSanitizer {
        shared,
        reserved: &[],
    };
    for collection in collections {
        let Some(list) = lists.get(&collection.slug) else {
            continue;
        };
        for (name, _) in list {
            let mut field = order_field(name);
            sanitizer.field(&mut field, 0, &Place::default(), &mut HashSet::new())?;
            collection.fields.insert(0, field);
        }
        collection.hooks.before_change.push(set_order(list.clone()));
    }
    settings.endpoints.push(reorder_endpoint(lists));
    Ok(())
}
