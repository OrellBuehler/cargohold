use cargohold::{Block, FieldAdmin, checkbox, code, json, text, textarea};

// Not ported yet: jsx, lexical-mdx/mdx/jsxBlocks/packageInstallOptions.ts:5
pub fn package_install_options() -> Block {
    Block::new("PackageInstallOptions")
        .field(textarea("packageId"))
        .field(checkbox("global"))
        .field(json("someObject"))
        .field(checkbox("update"))
        .field(text("uniqueId"))
        .field(code("someNestedObject").admin(FieldAdmin::new().hidden(true)))
}
