use cargohold::{BeforeValidateArgs, Document, Error, Result};

// Not ported yet: storage-azure/client-uploads/collections/MediaHeaderOnly.ts:18
//
// ({ data, req }) => {
//   const file = req.file
//
//   if (file?.name === 'no-content-tripwire.mp3') {
//     if (file.data.length !== 0 || file.tempFilePath) {
//       throw new Error('No-content upload was materialized')
//     }
//   }
//
//   if (file?.name === 'disguised.txt') {
//     if (file.mimetype !== 'image/png' || file.uploadReference) {
//       throw new Error('req.file does not match the processed file')
//     }
//   }
//
//   if (file?.name === 'header-only-tripwire.jpg') {
//     if (file.data.length > HEADER_PROBE_BYTE_LENGTH || file.tempFilePath) {
//       throw new Error('Header-only upload exceeded its memory boundary')
//     }
//   }
//
//   return data
// }
pub fn media_header_only_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "storage-azure/client-uploads/collections/MediaHeaderOnly.ts:18",
    ))
}
