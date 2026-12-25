use cargohold::{BeforeValidateArgs, Document, Error, Result};

// Not ported yet: storage-azure/client-uploads/collections/MediaHeaderOnlyWithSizes.ts:21
//
// ({ data, req }) => {
//   const file = req.file
//
//   if (file?.name === 'large-with-sizes.jpg') {
//     if (file.data.length !== 0 || !file.tempFilePath || !existsSync(file.tempFilePath)) {
//       throw new Error('Full client upload was not staged to disk')
//     }
//   }
//
//   return data
// }
pub fn media_header_only_with_sizes_before_validate(
    _: BeforeValidateArgs,
) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "storage-azure/client-uploads/collections/MediaHeaderOnlyWithSizes.ts:21",
    ))
}
