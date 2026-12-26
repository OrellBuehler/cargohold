use cargohold::{Block, FieldAdmin, Labels, relationship};

pub fn three_item_grid() -> Block {
    Block::new("threeItemGrid")
        .field(
            relationship("products", "products")
                .admin(FieldAdmin::new().is_sortable(true))
                .has_many(true)
                .label("Products to show")
                .max_rows(3)
                .min_rows(3),
        )
        .interface_name("ThreeItemGridBlock")
        .labels(Labels::new("Three Item Grid", "Three Item Grids"))
}
