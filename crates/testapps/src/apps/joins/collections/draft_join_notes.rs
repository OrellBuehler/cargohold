use cargohold::{Collection, relationship, text};

pub fn draft_join_notes() -> Collection {
    Collection::new("draft-join-notes")
        .read_access(|_| true)
        .field(relationship("localizedWorkspace", "draft-join-workspaces").localized())
        .field(text("title").localized())
        .field(relationship("workspace", "draft-join-workspaces"))
        .field(relationship("project", "draft-join-projects"))
}
