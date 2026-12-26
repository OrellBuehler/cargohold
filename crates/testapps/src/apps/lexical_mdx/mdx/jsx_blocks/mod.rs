pub mod banner;
pub mod code;
pub mod inline_code;
pub mod package_install_options;
pub mod rest_examples;
pub mod text_container;
pub mod text_container_no_trim;

use cargohold::{BlockJsx, Document, JsxExport, JsxExportArgs, JsxImportArgs, Result, document};

fn picked(from: &Document, names: &[&str]) -> Document {
    let filled = names.iter().filter_map(|name| from.get_key_value(*name));
    filled
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

fn text_jsx(name: &'static str) -> BlockJsx {
    BlockJsx::new()
        .import(move |args: JsxImportArgs| -> Result<_> {
            Ok(Some(document! { name: args.children }))
        })
        .export(move |args: JsxExportArgs| -> Result<_> {
            let text = args.fields.get(name).and_then(|text| text.as_str());
            Ok(Some(JsxExport::Tag {
                children: Some(text.unwrap_or_default().into()),
                props: Document::new(),
            }))
        })
}

fn props_jsx(names: &'static [&'static str]) -> BlockJsx {
    BlockJsx::new()
        .import(move |args: JsxImportArgs| -> Result<_> { Ok(Some(picked(&args.props, names))) })
        .export(move |args: JsxExportArgs| -> Result<_> {
            Ok(Some(JsxExport::Tag {
                children: None,
                props: picked(&args.fields, names),
            }))
        })
}
