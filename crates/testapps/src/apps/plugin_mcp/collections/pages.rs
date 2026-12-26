use cargohold::{AccessArgs, Block, Collection, IdType, blocks, js::Js, text, textarea};

pub fn pages() -> Collection {
    Collection::new("pages")
        .llm_instructions(
            "## System LLM instructions for the Pages Collection\n\n### What \
        to Include\n\n- Use clear headings and concise page content.\n- \
        Use the configured layout blocks.\n\n### What to Avoid\n\n- Do not \
        publish a page without a title.",
        )
        .update_access(pages_update_access)
        .field(text("title").required())
        .field(blocks("layout").block(hero()).block(text_content()))
        .versions(false)
}

fn pages_update_access(args: AccessArgs) -> bool {
    let id_type = args
        .req
        .cms
        .config
        .collection("pages")
        .and_then(|own| own.custom_id_type)
        .unwrap_or_else(|| args.req.cms.db.default_id_type());
    args.id.is_undefined()
        || args.id.type_of().is(if id_type == IdType::Number {
            "number"
        } else {
            "string"
        })
}

fn hero() -> Block {
    Block::new("hero")
        .interface_name("HeroBlock")
        .field(text("heading").required())
        .field(text("subheading"))
}

fn text_content() -> Block {
    Block::new("textContent").field(textarea("body"))
}
