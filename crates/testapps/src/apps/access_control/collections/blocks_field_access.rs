use cargohold::{
    Block, Collection, CollectionVersions, Error, FieldAccessArgs, Result, array, blocks, checkbox,
    group, tab, tabs, text, textarea,
};

pub fn blocks_field_access() -> Collection {
    Collection::new("blocks-field-access")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(
            array("rows").field(
                array("children")
                    .field(checkbox("allowCodeChanges").default_value(false))
                    .field(
                        text("code")
                            .update_access(code_update_access)
                            .default_value("default"),
                    ),
            ),
        )
        .field(text("title").required())
        .field(blocks("editableBlocks").block(test_block()))
        .field(
            blocks("queryRestrictedBlocks")
                .block(restricted_block())
                .block(summary_block())
                .block(detailed_block()),
        )
        .field(blocks("queryRestrictedBlockRefs").block("titleblock"))
        .field(
            blocks("parentRestrictedBlockRefs")
                .block("titleblock")
                .read_access(|_| false),
        )
        .field(
            blocks("readOnlyBlocks")
                .read_access(|_| true)
                .create_access(|_| false)
                .update_access(|_| false)
                .block(test_block2()),
        )
        .field(blocks("editableBlockRefs").block("titleblock"))
        .field(
            blocks("readOnlyBlockRefs")
                .read_access(|_| true)
                .create_access(|_| false)
                .update_access(|_| false)
                .block("titleblock"),
        )
        .field(
            tabs().tab(
                tab("tabReadOnlyTest")
                    .label("Tab Read-Only Test")
                    .field(
                        blocks("tabReadOnlyBlocks")
                            .read_access(|_| true)
                            .create_access(|_| false)
                            .update_access(|_| false)
                            .block(test_block3()),
                    )
                    .field(
                        blocks("tabReadOnlyBlockRefs")
                            .read_access(|_| true)
                            .create_access(|_| false)
                            .update_access(|_| false)
                            .block("titleblock"),
                    ),
            ),
        )
        .field(
            blocks("blockTypeRows")
                .block(locked_value_block())
                .block(open_value_block()),
        )
        .field(
            array("arrayRowsWithBlockType")
                .field(text("blockType"))
                .field(text("value").update_access(|_| false)),
        )
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: access-control/collections/BlocksFieldAccess/index.ts:30
//
// ({ siblingData }) => siblingData?.allowCodeChanges === true
fn code_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "access-control/collections/BlocksFieldAccess/index.ts:30",
    ))
}

fn test_block() -> Block {
    Block::new("testBlock")
        .field(text("title"))
        .field(textarea("content"))
}

fn restricted_block() -> Block {
    Block::new("restrictedBlock")
        .field(text("title"))
        .field(text("content").read_access(|_| false))
}

fn summary_block() -> Block {
    Block::new("summaryBlock")
        .field(group("details").field(text("summary")))
        .field(text("shared"))
}

fn detailed_block() -> Block {
    Block::new("detailedBlock")
        .field(group("details").field(text("title")))
        .field(text("shared").read_access(|_| false))
}

fn test_block2() -> Block {
    Block::new("testBlock2")
        .field(text("title"))
        .field(textarea("content"))
}

fn test_block3() -> Block {
    Block::new("testBlock3")
        .field(text("title"))
        .field(textarea("content"))
}

fn locked_value_block() -> Block {
    Block::new("lockedValueBlock").field(text("value").update_access(|_| false))
}

fn open_value_block() -> Block {
    Block::new("openValueBlock").field(text("value"))
}
