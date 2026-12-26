use std::collections::{HashMap, HashSet};

struct Field<'a> {
    name: &'a str,
    kind: &'a str,
    needs_arguments: bool,
}

enum Type<'a> {
    Object(Vec<Field<'a>>),
    Union(Vec<&'a str>),
}

pub struct Schema<'a>(HashMap<&'a str, Type<'a>>);

fn field(line: &str) -> Option<Field<'_>> {
    let (declaration, kind) = line.trim().rsplit_once(": ")?;
    let (name, arguments) = declaration.split_once('(').unwrap_or((declaration, ""));
    let kind = kind.split_whitespace().next()?;
    Some(Field {
        name,
        kind: kind.trim_matches(['[', ']', '!']),
        needs_arguments: arguments.contains('!'),
    })
}

impl<'a> Schema<'a> {
    pub fn parse(text: &'a str) -> Self {
        let mut types = HashMap::new();
        let mut open = None;
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("type ") {
                let name = name.split_whitespace().next().unwrap_or_default();
                open = Some((name, Vec::new()));
            } else if let Some((name, members)) = line
                .strip_prefix("union ")
                .and_then(|union| union.split_once(" = "))
            {
                types.insert(name, Type::Union(members.split(" | ").collect()));
            } else if line == "}" {
                if let Some((name, fields)) = open.take() {
                    types.insert(name, Type::Object(fields));
                }
            } else if let Some((_, fields)) = &mut open
                && let Some(field) = field(line)
            {
                fields.push(field);
            }
        }
        Self(types)
    }

    fn fields(&self, name: &str) -> &[Field<'a>] {
        match self.0.get(name) {
            Some(Type::Object(fields)) => fields,
            _ => &[],
        }
    }

    fn select_field(&self, field: &Field<'_>, prefix: &str, depth: usize) -> Option<String> {
        if field.needs_arguments {
            return None;
        }
        let inner = match self.0.contains_key(field.kind) {
            true => format!(" {{ {} }}", self.select(field.kind, depth.checked_sub(1)?)?),
            false => String::new(),
        };
        Some(match prefix {
            "" => format!("{}{inner}", field.name),
            prefix => format!("{prefix}_{}: {}{inner}", field.name, field.name),
        })
    }

    fn select(&self, name: &str, depth: usize) -> Option<String> {
        let selected = match self.0.get(name)? {
            Type::Object(fields) => fields
                .iter()
                .filter_map(|field| self.select_field(field, "", depth))
                .collect::<Vec<_>>(),
            Type::Union(members) => {
                let members = members.iter().map(|member| {
                    let fields = self.fields(member).iter();
                    let fields = fields.filter_map(|one| self.select_field(one, member, depth));
                    let fields = fields.collect::<Vec<_>>().join(" ");
                    format!("... on {member} {{ __typename {fields} }}")
                });
                members.collect()
            }
        };
        (!selected.is_empty()).then(|| selected.join(" "))
    }

    pub fn queries(&self, depth: usize) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut queries = Vec::new();
        for field in self.fields("Query") {
            if field.needs_arguments || !seen.insert(field.name) {
                continue;
            }
            let name = field.name;
            let own = self.fields(field.kind);
            let docs = own.iter().find(|field| field.name == "docs");
            let Some(docs) = docs else {
                let selected = own
                    .iter()
                    .filter_map(|field| self.select_field(field, "", depth));
                if own.is_empty() {
                    queries.push(format!("{{ {name} }}"));
                }
                queries.extend(selected.map(|field| format!("{{ {name} {{ {field} }} }}")));
                continue;
            };
            let totals = own.iter().filter(|field| field.name != "docs");
            let totals = totals.map(|field| field.name).collect::<Vec<_>>().join(" ");
            queries.push(format!("{{ {name}(limit: 2) {{ {totals} }} }}"));
            let fields = self.fields(docs.kind).iter();
            let fields = fields.filter_map(|field| self.select_field(field, "", depth));
            queries.extend(fields.map(|field| {
                format!("{{ {name}(limit: 5, sort: \"id\") {{ docs {{ id {field} }} }} }}")
            }));
        }
        queries
    }
}

#[cfg(test)]
mod tests {
    use super::Schema;

    const SCHEMA: &str = r#"
type Query {
  Post(id: Int!, draft: Boolean): Post
  Posts(limit: Int, sort: String): Posts
  Access: Access
}

type Posts {
  docs: [Post!]!
  totalDocs: Int!
}

type Post {
  id: Int!
  title: String
  owner: Owner
}

union Owner = Person | Company

type Person {
  name: String!
}

type Company {
  name: String
}

type Access {
  canAccessAdmin: Boolean!
}
"#;

    #[test]
    fn asks_for_each_field_on_its_own() {
        let queries = Schema::parse(SCHEMA).queries(3);
        assert_eq!(
            queries,
            [
                "{ Posts(limit: 2) { totalDocs } }",
                "{ Posts(limit: 5, sort: \"id\") { docs { id id } } }",
                "{ Posts(limit: 5, sort: \"id\") { docs { id title } } }",
                "{ Posts(limit: 5, sort: \"id\") { docs { id owner { \
                 ... on Person { __typename Person_name: name } \
                 ... on Company { __typename Company_name: name } } } } }",
                "{ Access { canAccessAdmin } }",
            ]
        );
    }
}
