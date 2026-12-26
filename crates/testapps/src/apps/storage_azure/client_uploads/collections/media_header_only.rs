use cargohold::{BeforeValidateArgs, Document, Error, Result};

const HEADER_PROBE_BYTE_LENGTH: usize = 1024 * 1024;

pub fn media_header_only_before_validate(args: BeforeValidateArgs) -> Result<Option<Document>> {
    let Some(file) = &args.req.file else {
        return Ok(Some(args.data));
    };
    let is_on_disk = file.temp_file_path.is_some();
    let problem = match file.name.as_str() {
        "no-content-tripwire.mp3" if !file.data.is_empty() || is_on_disk => {
            "No-content upload was materialized"
        }
        "disguised.txt" if file.mimetype != "image/png" || file.upload_reference.is_some() => {
            "req.file does not match the processed file"
        }
        "header-only-tripwire.jpg" if file.data.len() > HEADER_PROBE_BYTE_LENGTH || is_on_disk => {
            "Header-only upload exceeded its memory boundary"
        }
        _ => return Ok(Some(args.data)),
    };
    Err(Error::internal(problem))
}
