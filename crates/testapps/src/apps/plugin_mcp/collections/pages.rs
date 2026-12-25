use cargohold::{Access, AccessArgs, Block, Collection, Error, Result, blocks, text, textarea};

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

// Not ported yet: plugin-mcp/collections/Pages.ts:11
//
// ({ id, req }) => {
//   const idType = req.payload.collections.pages?.customIDType ?? req.payload.db.defaultIDType
//
//   return id === undefined || typeof id === (idType === 'number' ? 'number' : 'string')
// }
fn pages_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("plugin-mcp/collections/Pages.ts:11"))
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
