use cargohold::{
    Block, Collection, Labels, rich_text,
    richtext::{blocks_feature, fixed_toolbar_feature, lexical},
    text, textarea,
};

fn bench_block1() -> Block {
    Block::new("benchBlock1")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block2() -> Block {
    Block::new("benchBlock2")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block3() -> Block {
    Block::new("benchBlock3")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block4() -> Block {
    Block::new("benchBlock4")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block5() -> Block {
    Block::new("benchBlock5")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block6() -> Block {
    Block::new("benchBlock6")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block7() -> Block {
    Block::new("benchBlock7")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block8() -> Block {
    Block::new("benchBlock8")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block9() -> Block {
    Block::new("benchBlock9")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block10() -> Block {
    Block::new("benchBlock10")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block11() -> Block {
    Block::new("benchBlock11")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block12() -> Block {
    Block::new("benchBlock12")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block13() -> Block {
    Block::new("benchBlock13")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block14() -> Block {
    Block::new("benchBlock14")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block15() -> Block {
    Block::new("benchBlock15")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block16() -> Block {
    Block::new("benchBlock16")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block17() -> Block {
    Block::new("benchBlock17")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block18() -> Block {
    Block::new("benchBlock18")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block19() -> Block {
    Block::new("benchBlock19")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block20() -> Block {
    Block::new("benchBlock20")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block21() -> Block {
    Block::new("benchBlock21")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block22() -> Block {
    Block::new("benchBlock22")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block23() -> Block {
    Block::new("benchBlock23")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block24() -> Block {
    Block::new("benchBlock24")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block25() -> Block {
    Block::new("benchBlock25")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block26() -> Block {
    Block::new("benchBlock26")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block27() -> Block {
    Block::new("benchBlock27")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block28() -> Block {
    Block::new("benchBlock28")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block29() -> Block {
    Block::new("benchBlock29")
        .field(text("title"))
        .field(textarea("content"))
}

fn bench_block30() -> Block {
    Block::new("benchBlock30")
        .field(text("title"))
        .field(textarea("content"))
}

pub fn lexical_benchmark() -> Collection {
    Collection::new("lexical-benchmark")
        .labels(Labels::new("Lexical Benchmark", "Lexical Benchmarks"))
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    fixed_toolbar_feature().into(),
                    blocks_feature()
                        .block(bench_block1())
                        .block(bench_block2())
                        .block(bench_block3())
                        .block(bench_block4())
                        .block(bench_block5())
                        .block(bench_block6())
                        .block(bench_block7())
                        .block(bench_block8())
                        .block(bench_block9())
                        .block(bench_block10())
                        .block(bench_block11())
                        .block(bench_block12())
                        .block(bench_block13())
                        .block(bench_block14())
                        .block(bench_block15())
                        .block(bench_block16())
                        .block(bench_block17())
                        .block(bench_block18())
                        .block(bench_block19())
                        .block(bench_block20())
                        .block(bench_block21())
                        .block(bench_block22())
                        .block(bench_block23())
                        .block(bench_block24())
                        .block(bench_block25())
                        .block(bench_block26())
                        .block(bench_block27())
                        .block(bench_block28())
                        .block(bench_block29())
                        .block(bench_block30())
                        .into(),
                ]);
                features
            })),
        )
        .versions(false)
}
