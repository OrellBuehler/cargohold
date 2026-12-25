use cargohold::{Collection, Labels, rich_text};

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/LexicalBenchmark/index.ts:25
pub fn lexical_benchmark() -> Collection {
    Collection::new("lexical-benchmark")
        .labels(Labels::new("Lexical Benchmark", "Lexical Benchmarks"))
        .field(rich_text("richText"))
        .versions(false)
}
