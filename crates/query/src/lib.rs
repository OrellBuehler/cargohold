use cargohold_contracts::{Clause, Error, FlattenedField, Result, Sort, Where};

fn filter_paths(filter: &Where) -> Vec<&str> {
    filter
        .0
        .iter()
        .flat_map(|clause| match clause {
            Clause::And(filters) | Clause::Or(filters) => {
                filters.iter().flat_map(filter_paths).collect()
            }
            Clause::Field(condition) => vec![condition.path.as_str()],
            Clause::Invalid(_) => Vec::new(),
        })
        .collect()
}

pub fn check_access(fields: &[FlattenedField], filter: &Where, sort: Option<&Sort>) -> Result<()> {
    let mut paths = filter_paths(filter);
    paths.extend(sort.iter().flat_map(|sort| sort.keys()).map(|key| key.path));
    let mut hidden = Vec::new();
    for path in paths {
        let normalized = path.replace("__", ".");
        let mut level = fields;
        if normalized == "id" {
            continue;
        }
        for segment in normalized.split('.') {
            let Some(field) = level.iter().find(|field| field.name() == Some(segment)) else {
                break;
            };
            if field.hidden {
                hidden.push(path);
                break;
            }
            if field.access.read.is_some() {
                let what = format!("querying {path}, which has an access rule,");
                return Err(Error::not_implemented(&what));
            }
            level = &field.fields;
        }
    }
    if hidden.is_empty() {
        Ok(())
    } else {
        Err(Error::query(hidden))
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{Collection, SanitizedCollection, field, group, text};

    use super::*;

    #[test]
    fn hidden_fields_cannot_be_queried() {
        let collection = SanitizedCollection::from(
            Collection::new("users")
                .field(text("name"))
                .field(text("hash").hidden())
                .field(group("meta").field(text("token").hidden()))
                .field(text("note").read_access(|_| false)),
        );
        let check = |filter: Where, sort: &[&str]| {
            let sort = Sort(sort.iter().map(|key| key.to_string()).collect());
            check_access(&collection.flattened_fields, &filter, Some(&sort))
                .map_err(|error| error.message.clone())
        };
        let name = || field("name").equals("a");
        assert_eq!(check(name(), &["-name", "id"]), Ok(()));
        assert_eq!(
            check(
                name().or(field("hash")
                    .like("a")
                    .and(field("meta__token").exists(true))),
                &["-hash"]
            ),
            Err("The following paths cannot be queried: hash, meta__token, hash".into())
        );
        assert!(check(field("note").equals("a"), &[]).is_err());
    }
}
