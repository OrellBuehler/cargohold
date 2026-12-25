use cargohold_contracts::{Field, PathSegment};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Paths {
    pub path: String,
    pub schema: String,
    pub index: String,
}

fn join(parent: &str, separator: char, child: &str) -> String {
    if parent.is_empty() {
        child.into()
    } else {
        format!("{parent}{separator}{child}")
    }
}

fn split_last(path: &str) -> (&str, &str) {
    path.rsplit_once('.').unwrap_or(("", path))
}

impl Paths {
    pub fn of(&self, field: &Field, index: usize) -> Self {
        let parent = match split_last(&self.path) {
            (above, last) if last.starts_with("_index-") => above,
            _ => &self.path,
        };
        if let Some(name) = field.name() {
            return Self {
                path: join(parent, '.', name),
                schema: join(&self.schema, '.', name),
                index: String::new(),
            };
        }
        let index_path = join(&self.index, '-', &index.to_string());
        let own = format!("_index-{index_path}");
        Self {
            path: join(parent, '.', &own),
            schema: if split_last(&self.schema).1.starts_with("_index-") {
                format!("{}-{index}", self.schema)
            } else {
                join(&self.schema, '.', &own)
            },
            index: index_path,
        }
    }

    pub fn row(&self, index: usize, block: Option<&str>) -> Self {
        Self {
            path: format!("{}.{index}", self.path),
            schema: match block {
                Some(block) => format!("{}.{block}", self.schema),
                None => self.schema.clone(),
            },
            index: String::new(),
        }
    }

    pub fn inside(&self, field: &Field, parent: &Self) -> Self {
        Self {
            path: if field.name().is_some() {
                self.path.clone()
            } else {
                parent.path.clone()
            },
            ..self.clone()
        }
    }

    pub fn segments(&self) -> Vec<PathSegment> {
        self.path
            .split('.')
            .filter(|segment| !segment.is_empty())
            .map(|segment| match segment.parse() {
                Ok(index) => PathSegment::Index(index),
                Err(_) => PathSegment::Key(segment.into()),
            })
            .collect()
    }

    pub fn schema_segments(&self) -> Vec<String> {
        self.schema
            .split('.')
            .filter(|segment| !segment.is_empty())
            .map(Into::into)
            .collect()
    }

    pub fn index_segments(&self) -> Vec<usize> {
        self.index
            .split('-')
            .filter_map(|index| index.parse().ok())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{group, row, tab, tabs, text, unnamed_tab};

    use super::*;

    #[test]
    fn paths_match_payload() {
        let all = |paths: &Paths| {
            (
                paths.path.clone(),
                paths.schema.clone(),
                paths.index.clone(),
            )
        };
        let strings = |path: &str, schema: &str, index: &str| {
            (path.to_string(), schema.to_string(), index.to_string())
        };
        let top = Paths::default();
        let title: Field = text("title").into();
        assert_eq!(all(&top.of(&title, 3)), strings("title", "title", ""));

        let row_field: Field = row().into();
        let row_paths = top.of(&row_field, 1);
        assert_eq!(all(&row_paths), strings("_index-1", "_index-1", "1"));
        let in_row = row_paths.inside(&row_field, &top);
        assert_eq!(
            all(&in_row.of(&title, 0)),
            strings("title", "_index-1.title", "")
        );
        assert_eq!(
            all(&in_row.of(&row_field, 2)),
            strings("_index-1-2", "_index-1-2", "1-2")
        );

        let tabs_paths = top.of(&tabs().into(), 0);
        let named: Field = tab("seo").into();
        let named_paths = tabs_paths.of(&named, 0);
        assert_eq!(all(&named_paths), strings("seo", "_index-0.seo", ""));
        let unnamed: Field = unnamed_tab("Content").into();
        let unnamed_paths = tabs_paths.of(&unnamed, 1);
        assert_eq!(
            all(&unnamed_paths),
            strings("_index-0-1", "_index-0-1", "0-1")
        );
        assert_eq!(
            all(&unnamed_paths.inside(&unnamed, &tabs_paths).of(&title, 0)),
            strings("title", "_index-0-1.title", "")
        );

        let meta: Field = group("meta").into();
        let block = top.of(&meta, 0).row(2, Some("cta")).of(&title, 0);
        assert_eq!(all(&block), strings("meta.2.title", "meta.cta.title", ""));
        assert_eq!(
            block.segments(),
            ["meta".into(), PathSegment::Index(2), "title".into()]
        );
    }
}
