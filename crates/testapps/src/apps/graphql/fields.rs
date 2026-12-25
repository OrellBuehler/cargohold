use cargohold::{
    Block, Field, FieldAdmin, array, blocks, collapsible, group, json, row, tab, tabs, text,
    unnamed_group, unnamed_tab,
};

pub fn hidden_fields() -> Vec<Field> {
    vec![
        text("visible").into(),
        text("adminOnly")
            .admin(FieldAdmin::new().hidden(true))
            .into(),
        text("secret")
            .hidden()
            .default_value("internal default")
            .required()
            .into(),
        text("hookSecret")
            .hidden()
            .before_change(|_| json!("internal hook"))
            .into(),
        group("group")
            .field(text("visible"))
            .field(
                text("secret")
                    .hidden()
                    .required()
                    .default_value("group default"),
            )
            .into(),
        group("emptyGroup").field(text("secret").hidden()).into(),
        array("rows")
            .field(text("visible"))
            .field(text("secret").hidden())
            .into(),
        row()
            .field(text("rowVisible"))
            .field(text("rowSecret").hidden())
            .into(),
        collapsible("Collapsible")
            .field(text("collapsibleVisible"))
            .field(text("collapsibleSecret").hidden())
            .into(),
        unnamed_group()
            .field(text("unnamedGroupVisible"))
            .field(text("unnamedGroupSecret").hidden())
            .into(),
        tabs()
            .tab(
                unnamed_tab("Unnamed tab")
                    .field(text("tabVisible"))
                    .field(text("tabSecret").hidden()),
            )
            .tab(
                tab("namedTab")
                    .field(text("visible"))
                    .field(text("secret").hidden()),
            )
            .tab(tab("emptyTab").field(text("secret").hidden()))
            .into(),
        blocks("hiddenBlocks").hidden().block(hidden_block()).into(),
        blocks("blocks").block(hidden_fields_content()).into(),
    ]
}

fn hidden_block() -> Block {
    Block::new("hidden-block").field(text("value"))
}

fn hidden_fields_content() -> Block {
    Block::new("hidden-fields-content")
        .field(text("visible"))
        .field(text("secret").hidden())
}
