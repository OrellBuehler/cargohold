use cargohold::{BeforeChangeArgs, Document, Error, ReadHookArgs, Result};

// Not ported yet: lexical-mdx/mdx/hooks.ts:74
//
// ({ collection, data, context }) => {
//   if (context.seed) {
//     return data
//   }
//   const docFilePath = path.join(docsBasePath, data.docPath)
//
//   const field: RichTextField = collection.fields.find(
//     (field) => 'name' in field && field.name === 'richText',
//   ) as RichTextField
//   const value = data[field.name]
//
//   const editorConfig: SanitizedServerEditorConfig = (field.editor as LexicalRichTextAdapter)
//     .editorConfig
//
//   const markdown = editorJSONToMDX({
//     editorState: value,
//     editorConfig,
//     frontMatterData: data.frontMatter,
//   })
//
//   if (markdown?.trim()?.length) {
//     // Write markdown to '../../../../docs/admin/overview.mdx'
//     fs.writeFileSync(docFilePath, markdown, {
//       encoding: 'utf-8',
//     })
//   }
//
//   return null // Do not save anything to database
// }
pub fn save_mdx_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("lexical-mdx/mdx/hooks.ts:74"))
}

// Not ported yet: lexical-mdx/mdx/hooks.ts:150
//
// ({ collection, doc, context }) => {
//   if (context.seed) {
//     return doc
//   }
//   const field: RichTextField = collection.fields.find(
//     (field) => 'name' in field && field.name === 'richText',
//   ) as RichTextField
//
//   const docFilePath = path.join(docsBasePath, doc.docPath)
//
//   const mdxWithFrontmatter = fs.readFileSync(docFilePath, {
//     encoding: 'utf-8',
//   })
//   const editorConfig: SanitizedServerEditorConfig = (field.editor as LexicalRichTextAdapter)
//     .editorConfig
//
//   const result = mdxToEditorJSON({
//     mdxWithFrontmatter,
//     editorConfig,
//   })
//
//   return {
//     ...doc,
//     richText: result.editorState,
//     frontMatter: result.frontMatter,
//   }
// }
pub fn load_mdx_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("lexical-mdx/mdx/hooks.ts:150"))
}
