use cargohold::{
    AdminConfig, Config, Dashboard, DashboardLayout, Document, Field, Function, I18n, Label,
    Localization, Req, ValidateArgs, Validity, Widget, WidgetInstance, WidgetWidth, document,
    group,
    js::{Js, Prop},
    relationship, select, tabs, text, textarea, unnamed_tab,
};

use crate::apps::dashboard::collections::{
    draft_posts, events, media, media_alt, revenue, tickets,
};

fn default_layout(req: Req) -> Vec<WidgetInstance> {
    let widget = |slug: &str, width: WidgetWidth, data: Option<Document>| WidgetInstance {
        data,
        widget_slug: slug.into(),
        width,
    };
    let mut widgets = vec![
        widget("welcome", WidgetWidth::Full, None),
        widget("activity", WidgetWidth::Full, Some(Document::new())),
        widget("collections", WidgetWidth::Full, None),
    ];
    for (collection, title) in [("tickets", "Tickets"), ("events", "Events")].repeat(2) {
        let data = document! { "collection": collection, "title": title };
        widgets.push(widget("count", WidgetWidth::XSmall, Some(data)));
    }
    let data = document! { "timeframe": "monthly", "title": "Revenue (Monthly)" };
    widgets.push(widget("revenue", WidgetWidth::Full, Some(data)));
    if req.user.prop("email").is("dev@payloadcms.com") {
        widgets.push(widget("private", WidgetWidth::Full, None));
    }
    widgets.extend([
        widget(
            "collection-query",
            WidgetWidth::Medium,
            Some(document! {
                "limit": 3,
                "relatedCollection": "revenue",
                "sortDirection": "desc",
                "sortField": "amount",
                "title": "Top revenue entries",
            }),
        ),
        widget(
            "collection-query",
            WidgetWidth::Medium,
            Some(document! {
                "limit": 25,
                "relatedCollection": "events",
                "sortDirection": "asc",
                "sortField": "startDate",
                "title": "Event timeline",
                "where": { "location": { "equals": "Dashboard demo" } },
            }),
        ),
        widget(
            "collection-query",
            WidgetWidth::XSmall,
            Some(document! {
                "limit": 3,
                "relatedCollection": "archived-posts",
                "sortDirection": "desc",
                "sortField": "updatedAt",
                "title": "Missing collection",
            }),
        ),
        widget(
            "collection-query",
            WidgetWidth::XSmall,
            Some(document! {
                "limit": 3,
                "relatedCollection": "tickets",
                "sortDirection": "desc",
                "sortField": "assignee",
                "title": "Non-sortable sort field",
            }),
        ),
        widget(
            "collection-query",
            WidgetWidth::XSmall,
            Some(document! {
                "limit": 3,
                "relatedCollection": "events",
                "sortDirection": "asc",
                "sortField": "startDate",
                "title": "Missing filter field",
                "where": { "visibility": { "equals": "public" } },
            }),
        ),
        widget(
            "collection-query",
            WidgetWidth::XSmall,
            Some(document! {
                "limit": 3,
                "relatedCollection": "revenue",
                "sortDirection": "desc",
                "sortField": "total",
                "title": "Multiple stale fields",
                "where": { "channel": { "equals": "enterprise" } },
            }),
        ),
        widget(
            "collection-query",
            WidgetWidth::Medium,
            Some(document! {
                "limit": 5,
                "relatedCollection": "events",
                "sortDirection": "desc",
                "sortField": "details.priority",
                "title": "Events by priority",
                "where": { "location": { "equals": "Nested field demo" } },
            }),
        ),
    ]);
    widgets
}

fn description_validate(args: ValidateArgs) -> Validity {
    if args.value.is_truthy() && args.value.length().to_number() < 10.0 {
        return Validity::from("Description must be at least 10 characters");
    }
    Validity::Valid
}

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .components(document! {
                    "afterDashboard": ["./components/BeforeOrAfterDashboard.js"],
                    "beforeDashboard": ["./components/BeforeOrAfterDashboard.js"],
                })
                .dashboard(
                    Dashboard::new()
                        .default_layout(DashboardLayout::Function(Function::new(default_layout)))
                        .widgets([
                            Widget::new("count", "./components/Count.tsx#default")
                                .fields([
                                    Field::from(text("title").required()),
                                    Field::from(select(
                                        "collection",
                                        [("tickets", "Tickets"), ("events", "Events")],
                                    )),
                                ])
                                .label(Label::languages([
                                    ("en", "Count Widget"),
                                    ("es", "Widget de Conteo"),
                                ]))
                                .max_width(WidgetWidth::Medium),
                            Widget::new("private", "./components/Private.tsx#default")
                                .label("Private Widget"),
                            Widget::new("revenue", "./components/Revenue.tsx#default")
                                .label(Label::new(|i18n: I18n| {
                                    if i18n.language.is("es") {
                                        "Gráfico de Ingresos".into()
                                    } else {
                                        "Revenue Chart".into()
                                    }
                                }))
                                .min_width(WidgetWidth::Medium),
                            Widget::new("page-query", "./components/PageQuery.tsx#default")
                                .label("Page Query Widget"),
                            Widget::new("configurable", "./components/Configurable.tsx#default")
                                .fields([
                                    Field::from(text("title").localized().required()),
                                    Field::from(
                                        tabs()
                                            .tab(
                                                unnamed_tab("Ticket").field(relationship(
                                                    "relatedTicket",
                                                    "tickets",
                                                )),
                                            )
                                            .tab(
                                                unnamed_tab("Details").field(
                                                    textarea("description")
                                                        .validate(description_validate),
                                                ),
                                            ),
                                    ),
                                    Field::from(
                                        group("nestedGroup").field(text("nestedText").localized()),
                                    ),
                                ])
                                .label("Configurable Widget"),
                        ]),
                ),
        )
        .collection(draft_posts::draft_posts())
        .collection(tickets::tickets())
        .collection(revenue::revenue())
        .collection(events::events())
        .collection(media::media())
        .collection(media_alt::media_alt())
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
}
