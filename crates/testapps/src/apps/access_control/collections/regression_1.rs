use cargohold::{
    Block, Collection, array, blocks, group, rich_text, richtext::lexical, tab, tabs, text,
    unnamed_tab,
};

pub fn regression1() -> Collection {
    Collection::new("regression1")
        .create_access(|_| false)
        .read_access(|_| true)
        .field(
            group("group1")
                .field(rich_text("richText1").editor(lexical()))
                .field(text("text")),
        )
        .field(
            tabs()
                .tab(
                    tab("tab1")
                        .field(rich_text("richText2").editor(lexical()))
                        .field(blocks("blocks2").block(my_block())),
                )
                .tab(
                    unnamed_tab("tab2")
                        .field(rich_text("richText4").editor(lexical()))
                        .field(blocks("blocks3").block(my_block2())),
                ),
        )
        .field(array("array").field(rich_text("art").editor(lexical())))
        .field(
            array("arrayWithAccessFalse")
                .update_access(|_| false)
                .field(rich_text("richText6").editor(lexical())),
        )
        .field(blocks("blocks").block(my_block3()))
        .versions(false)
}

fn my_block() -> Block {
    Block::new("myBlock").field(rich_text("richText3").editor(lexical()))
}

fn my_block2() -> Block {
    Block::new("myBlock2").field(rich_text("richText5").editor(lexical()))
}

fn my_block3() -> Block {
    Block::new("myBlock3").field(rich_text("richText7").editor(lexical()))
}
