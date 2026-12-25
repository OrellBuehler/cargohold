use cargohold::{Block, Collection, array, blocks, group, rich_text, tab, tabs, text, unnamed_tab};

// Not ported yet: rich_text1: editor (lexicalEditor), access-control/collections/Regression-1/index.ts:19
// Not ported yet: rich_text2: editor (lexicalEditor), access-control/collections/Regression-1/index.ts:36
// Not ported yet: rich_text4: editor (lexicalEditor), access-control/collections/Regression-1/index.ts:62
// Not ported yet: art: editor (lexicalEditor), access-control/collections/Regression-1/index.ts:91
// Not ported yet: rich_text6: editor (lexicalEditor), access-control/collections/Regression-1/index.ts:105
pub fn regression1() -> Collection {
    Collection::new("regression1")
        .create_access(|_| false)
        .read_access(|_| true)
        .field(
            group("group1")
                .field(rich_text("richText1"))
                .field(text("text")),
        )
        .field(
            tabs()
                .tab(
                    tab("tab1")
                        .field(rich_text("richText2"))
                        .field(blocks("blocks2").block(my_block())),
                )
                .tab(
                    unnamed_tab("tab2")
                        .field(rich_text("richText4"))
                        .field(blocks("blocks3").block(my_block2())),
                ),
        )
        .field(array("array").field(rich_text("art")))
        .field(
            array("arrayWithAccessFalse")
                .update_access(|_| false)
                .field(rich_text("richText6")),
        )
        .field(blocks("blocks").block(my_block3()))
        .versions(false)
}

// Not ported yet: rich_text3: editor (lexicalEditor), access-control/collections/Regression-1/index.ts:48
fn my_block() -> Block {
    Block::new("myBlock").field(rich_text("richText3"))
}

// Not ported yet: rich_text5: editor (lexicalEditor), access-control/collections/Regression-1/index.ts:74
fn my_block2() -> Block {
    Block::new("myBlock2").field(rich_text("richText5"))
}

// Not ported yet: rich_text7: editor (lexicalEditor), access-control/collections/Regression-1/index.ts:119
fn my_block3() -> Block {
    Block::new("myBlock3").field(rich_text("richText7"))
}
