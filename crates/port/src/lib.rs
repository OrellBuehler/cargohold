use oxc::{allocator::Allocator, parser::Parser, span::SourceType};

pub fn check_syntax(path: &str, source: &str) -> Result<(), String> {
    let kind = SourceType::from_path(path).map_err(|error| error.to_string())?;
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, kind).parse();
    match parsed.diagnostics.first() {
        Some(error) => Err(format!("{path}: {error}")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typescript_is_read() {
        assert!(check_syntax("a.ts", "export const a: Access = ({ req }) => !!req.user").is_ok());
        assert!(check_syntax("a.ts", "const = 1").is_err());
    }
}
