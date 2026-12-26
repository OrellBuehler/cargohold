use cargohold_contracts::{ComponentData, ComponentDataArgs, Node, Result};
use indexmap::IndexMap;

use crate::component::Props;

pub(crate) async fn load(
    args: &ComponentDataArgs,
    mut nodes: Vec<&mut Node>,
) -> Result<Option<String>> {
    let functions = &args.req.cms.config.admin.component_data;
    if functions.is_empty() {
        return Ok(None);
    }
    let mut data = IndexMap::<String, Props>::new();
    for node in &mut nodes {
        node.add_props(&mut |component| {
            if functions.contains_key(component) {
                data.entry(component.into()).or_default();
            }
            None
        });
    }
    for (component, props) in &mut data {
        match functions[component].call(args.clone()).await? {
            ComponentData::Props(own) => {
                props.extend(own.into_iter().map(|(name, value)| (name, value.into())));
            }
            ComponentData::Redirect(url) => return Ok(Some(url)),
        }
    }
    for node in nodes {
        node.add_props(&mut |component| data.get(component).cloned());
    }
    Ok(None)
}
