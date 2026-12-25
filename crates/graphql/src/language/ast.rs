#[derive(Clone, Copy, Debug)]
pub struct Name<'a> {
    pub position: usize,
    pub value: &'a str,
}

#[derive(Debug)]
pub struct Document<'a> {
    pub definitions: Vec<Definition<'a>>,
}

#[derive(Debug)]
pub enum Definition<'a> {
    Operation(Operation<'a>),
    Fragment(Fragment<'a>),
    TypeSystem(TypeSystem<'a>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationKind {
    Query,
    Mutation,
    Subscription,
}

impl OperationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            OperationKind::Query => "query",
            OperationKind::Mutation => "mutation",
            OperationKind::Subscription => "subscription",
        }
    }
}

#[derive(Debug)]
pub struct Operation<'a> {
    pub position: usize,
    pub kind: OperationKind,
    pub name: Option<Name<'a>>,
    pub variables: Vec<VariableDefinition<'a>>,
    pub directives: Vec<Directive<'a>>,
    pub selections: SelectionSet<'a>,
}

#[derive(Debug)]
pub struct VariableDefinition<'a> {
    pub position: usize,
    pub name: Name<'a>,
    pub type_node: TypeNode<'a>,
    pub default_value: Option<ValueNode<'a>>,
    pub directives: Vec<Directive<'a>>,
}

#[derive(Debug)]
pub struct SelectionSet<'a> {
    pub position: usize,
    pub items: Vec<Selection<'a>>,
}

#[derive(Debug)]
pub enum Selection<'a> {
    Field(Field<'a>),
    Spread(Spread<'a>),
    Inline(InlineFragment<'a>),
}

#[derive(Debug)]
pub struct Field<'a> {
    pub position: usize,
    pub alias: Option<Name<'a>>,
    pub name: Name<'a>,
    pub arguments: Vec<Argument<'a>>,
    pub directives: Vec<Directive<'a>>,
    pub selections: Option<SelectionSet<'a>>,
}

impl<'a> Field<'a> {
    pub fn response_name(&self) -> &'a str {
        self.alias.unwrap_or(self.name).value
    }
}

#[derive(Debug)]
pub struct Argument<'a> {
    pub position: usize,
    pub name: Name<'a>,
    pub value: ValueNode<'a>,
}

#[derive(Debug)]
pub struct Spread<'a> {
    pub position: usize,
    pub name: Name<'a>,
    pub directives: Vec<Directive<'a>>,
}

#[derive(Debug)]
pub struct InlineFragment<'a> {
    pub position: usize,
    pub type_condition: Option<Name<'a>>,
    pub directives: Vec<Directive<'a>>,
    pub selections: SelectionSet<'a>,
}

#[derive(Debug)]
pub struct Fragment<'a> {
    pub position: usize,
    pub name: Name<'a>,
    pub type_condition: Name<'a>,
    pub directives: Vec<Directive<'a>>,
    pub selections: SelectionSet<'a>,
}

#[derive(Debug)]
pub struct Directive<'a> {
    pub position: usize,
    pub name: Name<'a>,
    pub arguments: Vec<Argument<'a>>,
}

#[derive(Clone, Debug)]
pub struct ValueNode<'a> {
    pub position: usize,
    pub kind: ValueKind<'a>,
}

#[derive(Clone, Debug)]
pub enum ValueKind<'a> {
    Variable(Name<'a>),
    Int(&'a str),
    Float(&'a str),
    String { value: String, block: bool },
    Boolean(bool),
    Null,
    Enum(&'a str),
    List(Vec<ValueNode<'a>>),
    Object(Vec<ObjectField<'a>>),
}

#[derive(Clone, Debug)]
pub struct ObjectField<'a> {
    pub position: usize,
    pub name: Name<'a>,
    pub value: ValueNode<'a>,
}

#[derive(Debug)]
pub struct TypeNode<'a> {
    pub position: usize,
    pub kind: TypeNodeKind<'a>,
}

#[derive(Debug)]
pub enum TypeNodeKind<'a> {
    Named(&'a str),
    List(Box<TypeNode<'a>>),
    NonNull(Box<TypeNode<'a>>),
}

impl<'a> TypeNode<'a> {
    pub fn name(&self) -> Name<'a> {
        match &self.kind {
            TypeNodeKind::Named(value) => Name {
                position: self.position,
                value,
            },
            TypeNodeKind::List(inner) | TypeNodeKind::NonNull(inner) => inner.name(),
        }
    }
}

#[derive(Debug)]
pub struct TypeSystem<'a> {
    pub position: usize,
    pub is_extension: bool,
    pub description: Option<String>,
    pub name: Option<Name<'a>>,
    pub kind: TypeSystemKind<'a>,
}

#[derive(Debug)]
pub enum TypeSystemKind<'a> {
    Schema,
    Scalar,
    Object(Vec<FieldDefinition<'a>>),
    Interface,
    Union(Vec<Name<'a>>),
    Enum(Vec<EnumValueDefinition<'a>>),
    Input(Vec<InputValueDefinition<'a>>),
    Directive,
}

#[derive(Debug)]
pub struct FieldDefinition<'a> {
    pub description: Option<String>,
    pub name: Name<'a>,
    pub arguments: Vec<InputValueDefinition<'a>>,
    pub type_node: TypeNode<'a>,
    pub directives: Vec<Directive<'a>>,
}

#[derive(Debug)]
pub struct InputValueDefinition<'a> {
    pub description: Option<String>,
    pub name: Name<'a>,
    pub type_node: TypeNode<'a>,
    pub default_value: Option<ValueNode<'a>>,
    pub directives: Vec<Directive<'a>>,
}

#[derive(Debug)]
pub struct EnumValueDefinition<'a> {
    pub description: Option<String>,
    pub name: Name<'a>,
    pub directives: Vec<Directive<'a>>,
}
