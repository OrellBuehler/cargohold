use cargohold::{Block, FieldAdmin, checkbox, code, json, text, textarea};

use super::props_jsx;

pub fn package_install_options() -> Block {
    Block::new("PackageInstallOptions")
        .field(textarea("packageId"))
        .field(checkbox("global"))
        .field(json("someObject"))
        .field(checkbox("update"))
        .field(text("uniqueId"))
        .field(code("someNestedObject").admin(FieldAdmin::new().hidden(true)))
        .jsx(props_jsx(&[
            "global",
            "packageId",
            "someNestedObject",
            "uniqueId",
            "update",
            "someObject",
        ]))
}
