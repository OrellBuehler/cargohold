use cargohold::{Config, Localization, TypescriptConfig};

use crate::apps::joins::collections::{
    draft_join_articles, draft_join_notes, draft_join_projects, draft_join_workspaces,
};

pub fn config(config: Config) -> Config {
    config
        .collection(draft_join_projects::draft_join_projects())
        .collection(draft_join_articles::draft_join_articles())
        .collection(draft_join_notes::draft_join_notes())
        .collection(draft_join_workspaces::draft_join_workspaces())
        .localization(Localization::new(vec!["en".into(), "fr".into()], "en"))
        .typescript(
            TypescriptConfig::new()
                .auto_generate(false)
                .declare(false)
                .output_file("drafts-payload-types.ts"),
        )
}
