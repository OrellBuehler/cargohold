use serde::Serialize;

use crate::{Toggle, macros::model, toggle::toggles};

model! {
    #[derive(Clone, Debug, PartialEq, Serialize)]
    pub struct CollectionVersions {
        drafts: Toggle<Drafts>,
        max_per_doc: i64 = 100,
    }
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize)]
    pub struct GlobalVersions {
        drafts: Toggle<Drafts>,
        max: i64 = 100,
    }
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize)]
    pub struct Drafts {
        autosave: Toggle<Autosave>,
        localize_status: bool,
        schedule_publish: Toggle<SchedulePublish>,
        validate: bool,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Autosave {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval: Option<i64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub show_save_draft_button: bool,
}

impl Default for Autosave {
    fn default() -> Self {
        Self {
            interval: Some(2000),
            show_save_draft_button: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulePublish {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_intervals: Option<i64>,
}

toggles!(
    Autosave,
    CollectionVersions,
    Drafts,
    GlobalVersions,
    SchedulePublish,
);
