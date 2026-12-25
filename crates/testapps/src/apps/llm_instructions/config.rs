use cargohold::{
    AccessArgs, Collection, Config, Function, Global, Label, Labels, LlmInstructions,
    TypescriptConfig,
    js::{Js, Prop},
    text,
};

use crate::apps::llm_instructions::{collections::hidden_pages, globals::hidden_settings};

fn users() -> Collection {
    Collection::new("users").auth(true)
}

fn pages() -> Collection {
    Collection::new("pages")
        .read_access(|_| true)
        .field(text("title"))
        .labels(Labels::new(
            Label::languages([("de", "Seite"), ("en", "Page")]),
            Label::languages([("de", "Seiten"), ("en", "Pages")]),
        ))
        .llm_instructions(
            "## System LLM instructions for the Pages Collection\n\n### What \
        to Include\n\n- Use clear headings and concise page content.\n- \
        Use the configured layout blocks.\n\n### What to Avoid\n\n- Do not \
        publish a page without a title.",
        )
}

fn site_settings() -> Global {
    Global::new("site-settings")
        .field(text("title"))
        .label(Label::languages([
            ("de", "Einstellungen"),
            ("en", "Site Settings"),
        ]))
}

pub fn config(config: Config) -> Config {
    config
        .collection(hidden_pages::hidden_pages())
        .collection(users())
        .collection(pages())
        .global(hidden_settings::hidden_settings())
        .global(site_settings())
        .llm_instructions(LlmInstructions {
            access: Some(Function::new(|args: AccessArgs| {
                args.req.user.prop("email").is("dev@payloadcms.com")
            })),
            ..LlmInstructions::default()
        })
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
