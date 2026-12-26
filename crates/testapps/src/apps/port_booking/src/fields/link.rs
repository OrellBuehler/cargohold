use cargohold::{
    Result, ValidateArgs, Validity,
    js::{Js, Url, run},
};

pub fn url_validate(args: ValidateArgs) -> Validity {
    if !args.value.is_truthy() {
        return Validity::from("Required");
    }
    match run(|| -> Result<_> {
        Url::new(args.value.to_text())?;
        Ok(Validity::Valid)
    }) {
        Ok(value) => value,
        Err(_) => Validity::from("Not an address"),
    }
}
