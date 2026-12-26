use cargohold::{Access, AccessArgs, Block, Collection, Id, IdType, blocks, text, textarea};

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

fn pages_update_access(args: AccessArgs) -> Access {
    let cms = &args.req.cms;
    let pages = cms.config.collection("pages");
    let id_type = pages.and_then(|pages| pages.custom_id_type);
    let is_valid = match (&args.id, id_type.unwrap_or(cms.db.default_id_type())) {
        (None, _) | (Some(Id::Number(_)), IdType::Number) | (Some(Id::Text(_)), IdType::Text) => {
            true
        }
        _ => false,
    };
    is_valid.into()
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
