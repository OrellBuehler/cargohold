use cargohold::{BeforeValidateArgs, Document, Error, Result};

pub fn media_header_only_with_sizes_before_validate(
    args: BeforeValidateArgs,
) -> Result<Option<Document>> {
    if let Some(file) = &args.req.file
        && file.name == "large-with-sizes.jpg"
    {
        let is_on_disk = file
            .temp_file_path
            .as_ref()
            .is_some_and(|path| path.exists());
        if !file.data.is_empty() || !is_on_disk {
            return Err(Error::internal("Full client upload was not staged to disk"));
        }
    }
    Ok(Some(args.data))
}
