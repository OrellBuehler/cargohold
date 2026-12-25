use cargohold::{
    Collection, CollectionVersions, Upload, array, checkbox, field, group, join, relationship,
    select, text, upload,
};

pub fn topics() -> Collection {
    Collection::new("topics")
        .read_access(|_| true)
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required())
        .field(join(
            "members",
            ["articles", "draft-articles", "notes"],
            "topics",
        ))
        .field(join("articles", "articles", "topics"))
        .field(join(
            "sectionMembers",
            ["section-articles"],
            "related_sections.topics",
        ))
        .field(join(
            "primarySectionMembers",
            ["section-articles"],
            "related_sections.primaryTopic",
        ))
        .field(join(
            "localizedSectionMembers",
            ["section-articles"],
            "details.sections.topic",
        ))
        .field(join(
            "percentMembers",
            ["section-articles"],
            "topics%archived",
        ))
        .field(join(
            "sectionPercentMembers",
            ["section-articles"],
            "related_sections.topics%archived",
        ))
}

pub fn articles() -> Collection {
    Collection::new("articles")
        .read_access(|_| field("published").equals(true))
        .field(text("title").required())
        .field(checkbox("published"))
        .field(relationship("topics", "topics").has_many(true))
        .field(relationship("otherTopics", "topics").has_many(true))
}

pub fn notes() -> Collection {
    Collection::new("notes")
        .read_access(|_| true)
        .field(text("title").required())
        .field(relationship("topics", "topics"))
}

pub fn draft_articles() -> Collection {
    Collection::new("draft-articles")
        .read_access(|_| field("visible").equals(true))
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required())
        .field(checkbox("visible"))
        .field(select("tags", ["featured", "other"]).has_many(true))
        .field(relationship("topics", "topics").has_many(true))
}

pub fn media() -> Collection {
    Collection::new("join-media")
        .read_access(|_| true)
        .upload(Upload::new().disable_local_storage(true))
        .field(join("members", ["media-articles", "media-notes"], "media"))
}

pub fn media_articles() -> Collection {
    Collection::new("media-articles")
        .read_access(|_| true)
        .field(text("title").required())
        .field(upload("media", "join-media").has_many(true))
}

pub fn media_notes() -> Collection {
    Collection::new("media-notes")
        .read_access(|_| true)
        .field(text("title").required())
        .field(upload("media", "join-media"))
}

pub fn section_articles() -> Collection {
    Collection::new("section-articles")
        .read_access(|_| true)
        .field(text("title").required())
        .field(
            group("details")
                .localized()
                .field(array("sections").field(relationship("topic", "topics"))),
        )
        .field(relationship("topics%archived", "topics").has_many(true))
        .field(relationship("topicsXarchived", "topics").has_many(true))
        .field(
            array("related_sections")
                .field(relationship("primaryTopic", "topics"))
                .field(relationship("topics", "topics").has_many(true))
                .field(relationship("Topics", "topics").has_many(true))
                .field(relationship("topics%archived", "topics").has_many(true))
                .field(relationship("topicsXarchived", "topics").has_many(true))
                .field(array("nested").field(relationship("topics", "topics").has_many(true))),
        )
        .field(array("relatedXsections").field(relationship("topics", "topics").has_many(true)))
}
