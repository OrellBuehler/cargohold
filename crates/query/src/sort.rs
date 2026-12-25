use cargohold_contracts::{FlattenedField, SanitizedCollection, Sort, SortKey, Virtual};

use crate::{filter::version_path, paths::has_nested_fields};

fn written(path: &str, descending: bool) -> String {
    let sign = if descending { "-" } else { "" };
    format!("{sign}{path}")
}

pub fn resolve_virtual_sort(fields: &[FlattenedField], sort: &Sort) -> Sort {
    let resolve = |key: SortKey<'_>| {
        let mut fields = fields;
        for segment in key.path.split('.') {
            let Some(field) = fields.iter().find(|field| field.name() == Some(segment)) else {
                break;
            };
            if has_nested_fields(field) {
                fields = &field.fields;
            } else if let Some(Virtual::Path(path)) = &field.virtual_field {
                return written(path, key.descending);
            }
        }
        written(key.path, key.descending)
    };
    Sort(sort.keys().map(resolve).collect())
}

pub fn sort_for(collection: &SanitizedCollection, sort: Option<Sort>) -> Option<Sort> {
    sort.filter(|sort| !sort.is_empty())
        .or_else(|| collection.default_sort.clone())
        .map(|sort| resolve_virtual_sort(&collection.flattened_fields, &sort))
}

pub fn draft_sort(sort: Option<&Sort>) -> Sort {
    match sort.filter(|sort| !sort.is_empty()) {
        Some(sort) => Sort(
            sort.keys()
                .map(|key| written(&version_path(key.path), key.descending))
                .collect(),
        ),
        None => "-version.createdAt".into(),
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{flatten_fields, group, relationship, text};

    use super::*;

    #[test]
    fn virtual_fields_sort_by_their_path() {
        let fields = flatten_fields(&[
            relationship("author", "users").into(),
            text("authorName").virtual_path("author.name").into(),
            group("meta")
                .field(text("editorName").virtual_path("author.name"))
                .into(),
        ]);
        let sort = Sort::from(["-authorName", "meta.editorName", "unknown", "-title"]);
        assert_eq!(
            resolve_virtual_sort(&fields, &sort),
            Sort::from(["-author.name", "author.name", "unknown", "-title"])
        );
    }

    #[test]
    fn drafts_sort_by_the_version() {
        assert_eq!(
            draft_sort(Some(&Sort::from(["-id", "title"]))),
            Sort::from(["-parent", "version.title"])
        );
        assert_eq!(draft_sort(None), Sort::from(["-version.createdAt"]));
    }
}
