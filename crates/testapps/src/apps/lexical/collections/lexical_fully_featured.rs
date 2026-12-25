use cargohold::{Collection, Document, Error, Labels, ReadHookArgs, Result, rich_text};

// Not ported yet: lexical/collections/_LexicalFullyFeatured/index.ts:21
//
// ({ doc }) => {
//   const setNullItems = (nodes: RegressionBlockNode[]) => {
//     for (const node of nodes) {
//       if (
//         node.fields?.id === 'regular-block' ||
//         node.fields?.id === 'empty-array-block' ||
//         node.fields?.id === 'localized-empty-array-block' ||
//         node.fields?.id === 'inline-block'
//       ) {
//         node.fields.items = null
//       }
//
//       if (node.children) {
//         setNullItems(node.children)
//       }
//     }
//   }
//
//   const nodes = doc.richText?.root?.children as RegressionBlockNode[] | undefined
//   if (nodes) {
//     setNullItems(nodes)
//   }
//
//   return doc
// }
fn return_null_items_for_block_state_regression(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "lexical/collections/_LexicalFullyFeatured/index.ts:21",
    ))
}

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/_LexicalFullyFeatured/index.ts:60
pub fn lexical_fully_featured() -> Collection {
    Collection::new("lexical-fully-featured")
        .after_read(return_null_items_for_block_state_regression)
        .labels(Labels::new(
            "Lexical Fully Featured",
            "Lexical Fully Featured",
        ))
        .field(rich_text("richText"))
        .versions(false)
}
