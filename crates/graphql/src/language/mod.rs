pub mod ast;
pub mod block_string;
mod lexer;
mod parser;
mod printer;

pub use parser::{parse, parse_type};
pub use printer::{print_sorted_value, print_string, print_type, print_value};

use crate::error::GraphqlError;

fn syntax_error(position: usize, description: impl std::fmt::Display) -> GraphqlError {
    GraphqlError::new(format!("Syntax Error: {description}")).at([position])
}
