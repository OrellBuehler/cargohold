use cargohold::{
    CanTransformArgs, Response, Result, TransformRequestArgs, TransformedRequest, UploadTransformer,
};
use http::HeaderName;
use sha2::{Digest, Sha256};

const LIMIT: usize = 64 * 1024 * 1024;

pub fn prove_source_hash_transformer() -> UploadTransformer {
    UploadTransformer::new("prove-source-hash")
        .can_transform(|args: CanTransformArgs| args.req.query.contains_key("proveSourceHash"))
        .handle_request(async |args: TransformRequestArgs| -> Result<_> {
            let (mut parts, body) = args.source_file.call(()).await?.into_parts();
            let data = body.collect(LIMIT).await?;
            let hash = Sha256::digest(&data);
            let hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
            let name = HeaderName::from_static("x-source-hash");
            parts.headers.insert(name, hash.try_into()?);
            Ok(TransformedRequest {
                is_complete: true,
                response: Some(Response::from_parts(parts, data.into())),
            })
        })
        .mime_types(["image/*"])
}
