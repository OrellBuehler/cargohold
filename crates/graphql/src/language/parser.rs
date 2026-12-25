use super::{ast::*, lexer::*, syntax_error};
use crate::error::{GraphqlError, Result};

const MAX_DEPTH: usize = 200;

const DIRECTIVE_LOCATIONS: [&str; 19] = [
    "QUERY",
    "MUTATION",
    "SUBSCRIPTION",
    "FIELD",
    "FRAGMENT_DEFINITION",
    "FRAGMENT_SPREAD",
    "INLINE_FRAGMENT",
    "VARIABLE_DEFINITION",
    "SCHEMA",
    "SCALAR",
    "OBJECT",
    "FIELD_DEFINITION",
    "ARGUMENT_DEFINITION",
    "INTERFACE",
    "UNION",
    "ENUM",
    "ENUM_VALUE",
    "INPUT_OBJECT",
    "INPUT_FIELD_DEFINITION",
];

pub fn parse(source: &str) -> Result<Document<'_>> {
    let mut parser = Parser::new(source)?;
    let mut definitions = Vec::new();
    loop {
        definitions.push(parser.definition()?);
        if parser.is(TokenKind::EndOfFile) {
            return Ok(Document { definitions });
        }
    }
}

pub fn parse_type(source: &str) -> Result<TypeNode<'_>> {
    let mut parser = Parser::new(source)?;
    let type_node = parser.type_reference()?;
    parser.expect(TokenKind::EndOfFile)?;
    Ok(type_node)
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    token: Token<'a>,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Result<Self> {
        let lexer = Lexer::new(source);
        let token = lexer.next(0)?;
        Ok(Self {
            lexer,
            token,
            depth: 0,
        })
    }

    fn is(&self, kind: TokenKind) -> bool {
        self.token.kind == kind
    }

    fn lookahead(&self) -> Result<Token<'a>> {
        self.lexer.next(self.token.end)
    }

    fn advance(&mut self) -> Result<Token<'a>> {
        let next = self.lookahead()?;
        Ok(std::mem::replace(&mut self.token, next))
    }

    fn unexpected(token: &Token) -> GraphqlError {
        syntax_error(token.start, format!("Unexpected {}.", token.describe()))
    }

    fn expect(&mut self, kind: TokenKind) -> Result<Token<'a>> {
        if self.is(kind) {
            if kind == TokenKind::EndOfFile {
                return Ok(self.token.clone());
            }
            return self.advance();
        }
        Err(syntax_error(
            self.token.start,
            format!(
                "Expected {}, found {}.",
                kind.describe(),
                self.token.describe()
            ),
        ))
    }

    fn skip(&mut self, kind: TokenKind) -> Result<bool> {
        let is_found = self.is(kind);
        if is_found && kind != TokenKind::EndOfFile {
            self.advance()?;
        }
        Ok(is_found)
    }

    fn is_keyword(&self, keyword: &str) -> bool {
        self.is(TokenKind::Name) && self.token.text == keyword
    }

    fn expect_keyword(&mut self, keyword: &str) -> Result<()> {
        if self.skip_keyword(keyword)? {
            return Ok(());
        }
        Err(syntax_error(
            self.token.start,
            format!("Expected \"{keyword}\", found {}.", self.token.describe()),
        ))
    }

    fn skip_keyword(&mut self, keyword: &str) -> Result<bool> {
        let is_found = self.is_keyword(keyword);
        if is_found {
            self.advance()?;
        }
        Ok(is_found)
    }

    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth == MAX_DEPTH {
            return Err(syntax_error(
                self.token.start,
                format!("Document is nested more than {MAX_DEPTH} levels deep."),
            ));
        }
        self.depth += 1;
        let parsed = parse(self);
        self.depth -= 1;
        parsed
    }

    fn until<T>(&mut self, close: TokenKind, parse: fn(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let mut nodes = Vec::new();
        loop {
            nodes.push(parse(self)?);
            if self.skip(close)? {
                return Ok(nodes);
            }
        }
    }

    fn many<T>(
        &mut self,
        open: TokenKind,
        parse: fn(&mut Self) -> Result<T>,
        close: TokenKind,
    ) -> Result<Vec<T>> {
        self.expect(open)?;
        self.until(close, parse)
    }

    fn optional_many<T>(
        &mut self,
        open: TokenKind,
        parse: fn(&mut Self) -> Result<T>,
        close: TokenKind,
    ) -> Result<Vec<T>> {
        if self.skip(open)? {
            return self.until(close, parse);
        }
        Ok(Vec::new())
    }

    fn delimited<T>(
        &mut self,
        delimiter: TokenKind,
        parse: fn(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        self.skip(delimiter)?;
        let mut nodes = Vec::new();
        loop {
            nodes.push(parse(self)?);
            if !self.skip(delimiter)? {
                return Ok(nodes);
            }
        }
    }

    fn name(&mut self) -> Result<Name<'a>> {
        let token = self.expect(TokenKind::Name)?;
        Ok(Name {
            position: token.start,
            value: token.text,
        })
    }

    fn definition(&mut self) -> Result<Definition<'a>> {
        if self.is(TokenKind::BraceLeft) {
            return Ok(Definition::Operation(self.operation()?));
        }
        let has_description = matches!(self.token.kind, TokenKind::String | TokenKind::BlockString);
        let keyword = match has_description {
            true => self.lookahead()?,
            false => self.token.clone(),
        };
        if keyword.kind == TokenKind::Name {
            match keyword.text {
                "schema" | "scalar" | "type" | "interface" | "union" | "enum" | "input"
                | "directive" => return Ok(Definition::TypeSystem(self.type_system()?)),
                _ if has_description => {
                    return Err(syntax_error(
                        self.token.start,
                        "Unexpected description, descriptions are supported only on type definitions.",
                    ));
                }
                "query" | "mutation" | "subscription" => {
                    return Ok(Definition::Operation(self.operation()?));
                }
                "fragment" => return Ok(Definition::Fragment(self.fragment_definition()?)),
                "extend" => return Ok(Definition::TypeSystem(self.type_extension()?)),
                _ => {}
            }
        }
        Err(Self::unexpected(&keyword))
    }

    fn operation(&mut self) -> Result<Operation<'a>> {
        let position = self.token.start;
        if self.is(TokenKind::BraceLeft) {
            return Ok(Operation {
                position,
                kind: OperationKind::Query,
                name: None,
                variables: Vec::new(),
                directives: Vec::new(),
                selections: self.selection_set()?,
            });
        }
        let kind = self.operation_kind()?;
        let name = match self.is(TokenKind::Name) {
            true => Some(self.name()?),
            false => None,
        };
        Ok(Operation {
            position,
            kind,
            name,
            variables: self.optional_many(
                TokenKind::ParenLeft,
                Self::variable_definition,
                TokenKind::ParenRight,
            )?,
            directives: self.directives(false)?,
            selections: self.selection_set()?,
        })
    }

    fn operation_kind(&mut self) -> Result<OperationKind> {
        let token = self.expect(TokenKind::Name)?;
        match token.text {
            "query" => Ok(OperationKind::Query),
            "mutation" => Ok(OperationKind::Mutation),
            "subscription" => Ok(OperationKind::Subscription),
            _ => Err(Self::unexpected(&token)),
        }
    }

    fn variable_definition(&mut self) -> Result<VariableDefinition<'a>> {
        let position = self.token.start;
        let name = self.variable()?;
        self.expect(TokenKind::Colon)?;
        Ok(VariableDefinition {
            position,
            name,
            type_node: self.type_reference()?,
            default_value: match self.skip(TokenKind::Equals)? {
                true => Some(self.value(true)?),
                false => None,
            },
            directives: self.directives(true)?,
        })
    }

    fn variable(&mut self) -> Result<Name<'a>> {
        self.expect(TokenKind::Dollar)?;
        self.name()
    }

    fn selection_set(&mut self) -> Result<SelectionSet<'a>> {
        let position = self.token.start;
        let items = self.nested(|parser| {
            parser.many(TokenKind::BraceLeft, Self::selection, TokenKind::BraceRight)
        })?;
        Ok(SelectionSet { position, items })
    }

    fn selection(&mut self) -> Result<Selection<'a>> {
        if self.is(TokenKind::Spread) {
            return self.fragment();
        }
        let position = self.token.start;
        let first = self.name()?;
        let (alias, name) = match self.skip(TokenKind::Colon)? {
            true => (Some(first), self.name()?),
            false => (None, first),
        };
        Ok(Selection::Field(Field {
            position,
            alias,
            name,
            arguments: self.arguments(false)?,
            directives: self.directives(false)?,
            selections: match self.is(TokenKind::BraceLeft) {
                true => Some(self.selection_set()?),
                false => None,
            },
        }))
    }

    fn arguments(&mut self, is_const: bool) -> Result<Vec<Argument<'a>>> {
        let parse = match is_const {
            true => |parser: &mut Self| parser.argument(true),
            false => |parser: &mut Self| parser.argument(false),
        };
        self.optional_many(TokenKind::ParenLeft, parse, TokenKind::ParenRight)
    }

    fn argument(&mut self, is_const: bool) -> Result<Argument<'a>> {
        let name = self.name()?;
        self.expect(TokenKind::Colon)?;
        Ok(Argument {
            position: name.position,
            name,
            value: self.value(is_const)?,
        })
    }

    fn fragment(&mut self) -> Result<Selection<'a>> {
        let position = self.expect(TokenKind::Spread)?.start;
        let has_condition = self.skip_keyword("on")?;
        if !has_condition && self.is(TokenKind::Name) {
            return Ok(Selection::Spread(Spread {
                position,
                name: self.name()?,
                directives: self.directives(false)?,
            }));
        }
        Ok(Selection::Inline(InlineFragment {
            position,
            type_condition: match has_condition {
                true => Some(self.name()?),
                false => None,
            },
            directives: self.directives(false)?,
            selections: self.selection_set()?,
        }))
    }

    fn fragment_definition(&mut self) -> Result<Fragment<'a>> {
        let position = self.token.start;
        self.expect_keyword("fragment")?;
        if self.token.value.as_deref().unwrap_or(self.token.text) == "on" {
            return Err(Self::unexpected(&self.token));
        }
        let name = self.name()?;
        self.expect_keyword("on")?;
        Ok(Fragment {
            position,
            name,
            type_condition: self.name()?,
            directives: self.directives(false)?,
            selections: self.selection_set()?,
        })
    }

    fn value(&mut self, is_const: bool) -> Result<ValueNode<'a>> {
        let position = self.token.start;
        let kind = match self.token.kind {
            TokenKind::BracketLeft => {
                self.advance()?;
                let mut values = Vec::new();
                self.nested(|parser| {
                    while !parser.skip(TokenKind::BracketRight)? {
                        values.push(parser.value(is_const)?);
                    }
                    Ok(())
                })?;
                ValueKind::List(values)
            }
            TokenKind::BraceLeft => {
                self.advance()?;
                let mut fields = Vec::new();
                self.nested(|parser| {
                    while !parser.skip(TokenKind::BraceRight)? {
                        let name = parser.name()?;
                        parser.expect(TokenKind::Colon)?;
                        fields.push(ObjectField {
                            position: name.position,
                            name,
                            value: parser.value(is_const)?,
                        });
                    }
                    Ok(())
                })?;
                ValueKind::Object(fields)
            }
            TokenKind::Int => ValueKind::Int(self.advance()?.text),
            TokenKind::Float => ValueKind::Float(self.advance()?.text),
            TokenKind::String | TokenKind::BlockString => {
                let token = self.advance()?;
                ValueKind::String {
                    value: token.value.unwrap_or_default(),
                    block: token.kind == TokenKind::BlockString,
                }
            }
            TokenKind::Name => match self.advance()?.text {
                "true" => ValueKind::Boolean(true),
                "false" => ValueKind::Boolean(false),
                "null" => ValueKind::Null,
                name => ValueKind::Enum(name),
            },
            TokenKind::Dollar if is_const => {
                let dollar = self.advance()?;
                if !self.is(TokenKind::Name) {
                    return Err(Self::unexpected(&dollar));
                }
                return Err(syntax_error(
                    position,
                    format!(
                        "Unexpected variable \"${}\" in constant value.",
                        self.token.text
                    ),
                ));
            }
            TokenKind::Dollar => ValueKind::Variable(self.variable()?),
            _ => return Err(Self::unexpected(&self.token)),
        };
        Ok(ValueNode { position, kind })
    }

    fn directives(&mut self, is_const: bool) -> Result<Vec<Directive<'a>>> {
        let mut directives = Vec::new();
        while self.is(TokenKind::At) {
            let position = self.advance()?.start;
            directives.push(Directive {
                position,
                name: self.name()?,
                arguments: self.arguments(is_const)?,
            });
        }
        Ok(directives)
    }

    fn type_reference(&mut self) -> Result<TypeNode<'a>> {
        let position = self.token.start;
        let kind = if self.skip(TokenKind::BracketLeft)? {
            let inner = self.nested(Self::type_reference)?;
            self.expect(TokenKind::BracketRight)?;
            TypeNodeKind::List(Box::new(inner))
        } else {
            TypeNodeKind::Named(self.name()?.value)
        };
        let node = TypeNode { position, kind };
        if self.skip(TokenKind::Bang)? {
            return Ok(TypeNode {
                position,
                kind: TypeNodeKind::NonNull(Box::new(node)),
            });
        }
        Ok(node)
    }

    fn description(&mut self) -> Result<Option<String>> {
        match self.token.kind {
            TokenKind::String | TokenKind::BlockString => Ok(self.advance()?.value),
            _ => Ok(None),
        }
    }

    fn type_system(&mut self) -> Result<TypeSystem<'a>> {
        let position = self.token.start;
        let description = self.description()?;
        let keyword = self.name()?.value;
        if keyword == "schema" {
            self.directives(true)?;
            self.many(
                TokenKind::BraceLeft,
                Self::operation_type,
                TokenKind::BraceRight,
            )?;
            return Ok(TypeSystem {
                position,
                is_extension: false,
                description,
                name: None,
                kind: TypeSystemKind::Schema,
            });
        }
        if keyword == "directive" {
            self.expect(TokenKind::At)?;
            let name = self.name()?;
            self.optional_many(
                TokenKind::ParenLeft,
                Self::input_value,
                TokenKind::ParenRight,
            )?;
            self.skip_keyword("repeatable")?;
            self.expect_keyword("on")?;
            self.delimited(TokenKind::Pipe, Self::directive_location)?;
            return Ok(TypeSystem {
                position,
                is_extension: false,
                description,
                name: Some(name),
                kind: TypeSystemKind::Directive,
            });
        }
        let name = self.name()?;
        let (kind, _) = self.type_body(keyword)?;
        Ok(TypeSystem {
            position,
            is_extension: false,
            description,
            name: Some(name),
            kind,
        })
    }

    fn type_extension(&mut self) -> Result<TypeSystem<'a>> {
        let keyword = self.lookahead()?;
        let is_known = keyword.kind == TokenKind::Name
            && matches!(
                keyword.text,
                "schema" | "scalar" | "type" | "interface" | "union" | "enum" | "input"
            );
        if !is_known {
            return Err(Self::unexpected(&keyword));
        }
        let position = self.advance()?.start;
        self.advance()?;
        let (name, kind, is_empty) = if keyword.text == "schema" {
            let directives = self.directives(true)?;
            let types = self.optional_many(
                TokenKind::BraceLeft,
                Self::operation_type,
                TokenKind::BraceRight,
            )?;
            let is_empty = directives.is_empty() && types.is_empty();
            (None, TypeSystemKind::Schema, is_empty)
        } else {
            let name = self.name()?;
            let (kind, is_empty) = self.type_body(keyword.text)?;
            (Some(name), kind, is_empty)
        };
        if is_empty {
            return Err(Self::unexpected(&self.token));
        }
        Ok(TypeSystem {
            position,
            is_extension: true,
            description: None,
            name,
            kind,
        })
    }

    fn type_body(&mut self, keyword: &str) -> Result<(TypeSystemKind<'a>, bool)> {
        let has_interfaces = matches!(keyword, "type" | "interface");
        let interfaces = match has_interfaces && self.skip_keyword("implements")? {
            true => self.delimited(TokenKind::Ampersand, Self::name)?,
            false => Vec::new(),
        };
        let has_directives = !self.directives(true)?.is_empty();
        let (open, close) = (TokenKind::BraceLeft, TokenKind::BraceRight);
        let (kind, is_empty) = match keyword {
            "type" | "interface" => {
                let fields = self.optional_many(open, Self::field_definition, close)?;
                let is_empty = interfaces.is_empty() && fields.is_empty();
                match keyword {
                    "type" => (TypeSystemKind::Object(fields), is_empty),
                    _ => (TypeSystemKind::Interface, is_empty),
                }
            }
            "union" => {
                let types = match self.skip(TokenKind::Equals)? {
                    true => self.delimited(TokenKind::Pipe, Self::name)?,
                    false => Vec::new(),
                };
                let is_empty = types.is_empty();
                (TypeSystemKind::Union(types), is_empty)
            }
            "enum" => {
                let values = self.optional_many(open, Self::enum_value, close)?;
                let is_empty = values.is_empty();
                (TypeSystemKind::Enum(values), is_empty)
            }
            "input" => {
                let fields = self.optional_many(open, Self::input_value, close)?;
                let is_empty = fields.is_empty();
                (TypeSystemKind::Input(fields), is_empty)
            }
            _ => (TypeSystemKind::Scalar, true),
        };
        Ok((kind, is_empty && !has_directives))
    }

    fn operation_type(&mut self) -> Result<()> {
        self.operation_kind()?;
        self.expect(TokenKind::Colon)?;
        self.name()?;
        Ok(())
    }

    fn field_definition(&mut self) -> Result<FieldDefinition<'a>> {
        let description = self.description()?;
        let name = self.name()?;
        let arguments = self.optional_many(
            TokenKind::ParenLeft,
            Self::input_value,
            TokenKind::ParenRight,
        )?;
        self.expect(TokenKind::Colon)?;
        Ok(FieldDefinition {
            description,
            name,
            arguments,
            type_node: self.type_reference()?,
            directives: self.directives(true)?,
        })
    }

    fn input_value(&mut self) -> Result<InputValueDefinition<'a>> {
        let description = self.description()?;
        let name = self.name()?;
        self.expect(TokenKind::Colon)?;
        Ok(InputValueDefinition {
            description,
            name,
            type_node: self.type_reference()?,
            default_value: match self.skip(TokenKind::Equals)? {
                true => Some(self.value(true)?),
                false => None,
            },
            directives: self.directives(true)?,
        })
    }

    fn enum_value(&mut self) -> Result<EnumValueDefinition<'a>> {
        let description = self.description()?;
        if ["true", "false", "null"].contains(&self.token.text) {
            return Err(syntax_error(
                self.token.start,
                format!(
                    "{} is reserved and cannot be used for an enum value.",
                    self.token.describe()
                ),
            ));
        }
        Ok(EnumValueDefinition {
            description,
            name: self.name()?,
            directives: self.directives(true)?,
        })
    }

    fn directive_location(&mut self) -> Result<()> {
        let token = self.token.clone();
        if DIRECTIVE_LOCATIONS.contains(&self.name()?.value) {
            return Ok(());
        }
        Err(Self::unexpected(&token))
    }
}
