use cargohold::{
    Block, Collection, Config, FieldAdmin, Localization, TypescriptConfig, array, blocks, group,
    text,
};

fn arrays() -> Collection {
    Collection::new("arrays")
        .field(
            array("arrayOfFields")
                .admin(FieldAdmin::new().init_collapsed(true))
                .field(text("required").required())
                .field(text("optional"))
                .field(
                    array("innerArrayOfFields")
                        .field(text("required").required())
                        .field(text("optional")),
                ),
        )
        .versions(false)
}

fn complex() -> Collection {
    Collection::new("complex")
        .field(array("localizedArray").field(text("text")).localized())
        .field(group("group").field(array("groupArray").field(text("text"))))
        .field(
            group("localizedGroup")
                .field(array("localizedGroupArray").field(text("text")))
                .localized(),
        )
        .field(blocks("blocks").block(content()))
        .versions(false)
}

fn content() -> Block {
    Block::new("content")
        .field(text("text"))
        .field(array("innerArray").field(text("text")))
}

pub fn config(config: Config) -> Config {
    config
        .collection(arrays())
        .collection(complex())
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
