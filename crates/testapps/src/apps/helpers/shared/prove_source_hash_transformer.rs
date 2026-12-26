use cargohold::{Error, Result, TransformRequestArgs, TransformedRequest};

// Not ported yet: __helpers/shared/proveSourceHashTransformer.ts:19
//
// async ({ getSourceFile }) => {
//   const source = await getSourceFile()
//   const bytes = Buffer.from(await source.arrayBuffer())
//   const hash = createHash('sha256').update(bytes).digest('hex')
//
//   return {
//     response: new Response(bytes, {
//       headers: {
//         ...Object.fromEntries(source.headers),
//         'X-Source-Hash': hash,
//       },
//       status: source.status,
//     }),
//     status: 'complete',
//   }
// }
pub fn handle_request(_: TransformRequestArgs) -> Result<TransformedRequest> {
    Err(Error::not_implemented(
        "__helpers/shared/proveSourceHashTransformer.ts:19",
    ))
}
