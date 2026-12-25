use cargohold_contracts::{
    Collection, DashboardLayout, Field, FieldAdmin, Hidden, SelectOption, Widget, WidgetInstance,
    WidgetWidth, json, number, select, text,
};

use crate::base_fields::translated;

fn shown(name: &str) -> FieldAdmin {
    let mut admin = FieldAdmin::new();
    admin.components.field = Some(format!("@payloadcms/ui#{name}").into());
    admin
}

fn is_visible(collection: &&Collection) -> bool {
    !matches!(collection.admin.hidden, Some(Hidden::Always(true)))
}

fn options<'a>(collections: impl Iterator<Item = &'a Collection>) -> Vec<SelectOption> {
    collections
        .map(|collection| SelectOption::Labeled {
            label: collection.labels.as_ref().map_or_else(
                || collection.slug.as_str().into(),
                |labels| labels.plural.clone(),
            ),
            value: collection.slug.clone(),
        })
        .collect()
}

pub(crate) fn default_widgets(collections: &[Collection]) -> Vec<Widget> {
    let visible = options(collections.iter().filter(is_visible));
    let query: Vec<Field> = vec![
        text("title")
            .label(translated("dashboard:widgetTitleLabel"))
            .into(),
        select("relatedCollection", visible.clone())
            .label(translated("general:collection"))
            .required()
            .into(),
        json("where")
            .admin(shown("QueryPresetsWhereField"))
            .label(translated("general:filters"))
            .into(),
        text("sortField")
            .admin(shown("CollectionQuerySortField"))
            .label(translated("dashboard:widgetSortFieldLabel"))
            .into(),
        select(
            "sortDirection",
            [
                ("asc", translated("general:ascending")),
                ("desc", translated("general:descending")),
            ],
        )
        .default_value("desc")
        .label(translated("dashboard:widgetSortDirectionLabel"))
        .into(),
        number("limit")
            .default_value(5)
            .label(translated("dashboard:widgetLimitLabel"))
            .max(25.0)
            .min(1.0)
            .into(),
    ];
    let recent = select("excludedCollections", visible)
        .admin(shown("CollectionFilter").description(translated(
            "dashboard:widgetRecentlyViewedFilterDescription",
        )))
        .has_many(true)
        .label(translated("general:collections"));
    let mut widgets = vec![
        Widget::new("welcome", "@payloadcms/ui/rsc#WelcomeWidget")
            .label(translated("general:welcome"))
            .max_width(WidgetWidth::Full)
            .min_width(WidgetWidth::Full),
        Widget::new("collections", "@payloadcms/ui/rsc#CollectionCards")
            .min_width(WidgetWidth::Full),
        Widget::new(
            "collection-query",
            "@payloadcms/ui/rsc#CollectionQueryWidget",
        )
        .fields(query)
        .min_width(WidgetWidth::XSmall),
        Widget::new("activity", "@payloadcms/ui/rsc#ActivityWidget")
            .fields([recent])
            .label(translated("dashboard:widgetRecentsAndPinned"))
            .min_width(WidgetWidth::Small),
    ];
    let uploads = options(collections.iter().filter(is_visible).filter(|collection| {
        collection
            .upload
            .get()
            .is_some_and(|upload| upload.bulk_upload)
    }));
    if !uploads.is_empty() {
        let excluded = select("excludedCollections", uploads)
            .admin(shown("UploadDropzoneCollectionsField"))
            .has_many(true)
            .label(translated("general:collections"));
        widgets.push(
            Widget::new("upload-dropzone", "@payloadcms/ui/rsc#UploadDropzoneWidget")
                .fields([excluded])
                .label(translated("dashboard:widgetUploadFiles"))
                .min_width(WidgetWidth::XSmall),
        );
    }
    widgets
}

pub(crate) fn default_layout() -> DashboardLayout {
    DashboardLayout::Fixed(
        ["welcome", "activity", "collections"]
            .map(|slug| WidgetInstance {
                data: None,
                widget_slug: slug.into(),
                width: WidgetWidth::Full,
            })
            .into(),
    )
}
