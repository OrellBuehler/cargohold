use cargohold::{
    AdminConfig, Config, Dashboard, DashboardLayout, Error, Field, Function, I18n, Label,
    Localization, Req, Result, ValidateArgs, Validity, Widget, WidgetInstance, WidgetWidth,
    document, group, js::Js, relationship, select, tabs, text, textarea, unnamed_tab,
};

use crate::apps::dashboard::collections::{
    draft_posts, events, media, media_alt, revenue, tickets,
};

// Not ported yet: dashboard/config.ts:33
//
// ({ req: { user } }) => {
//   const baseWidgets: WidgetInstance[] = [
//     {
//       widgetSlug: 'welcome',
//       width: 'full',
//     },
//     {
//       data: {},
//       widgetSlug: 'activity',
//       width: 'full',
//     },
//     {
//       widgetSlug: 'collections',
//       width: 'full',
//     },
//     ...Array.from({ length: 4 }, (_value, index): WidgetInstance<'count'> => ({
//       data: {
//         collection: index % 2 === 0 ? 'tickets' : 'events',
//         title: index % 2 === 0 ? 'Tickets' : 'Events',
//       },
//       widgetSlug: 'count',
//       width: 'x-small',
//     })),
//     {
//       data: {
//         timeframe: 'monthly',
//         title: 'Revenue (Monthly)',
//       },
//       widgetSlug: 'revenue',
//       width: 'full',
//     },
//   ]
//
//   if (user?.email === 'dev@payloadcms.com') {
//     baseWidgets.push({
//       widgetSlug: 'private',
//       width: 'full',
//     })
//   }
//
//   const collectionQueryWidgets: WidgetInstance[] = [
//     {
//       data: {
//         limit: 3,
//         relatedCollection: 'revenue',
//         sortDirection: 'desc',
//         sortField: 'amount',
//         title: 'Top revenue entries',
//       },
//       widgetSlug: 'collection-query',
//       width: 'medium',
//     },
//     {
//       data: {
//         limit: 25,
//         relatedCollection: 'events',
//         sortDirection: 'asc',
//         sortField: 'startDate',
//         title: 'Event timeline',
//         where: {
//           location: {
//             equals: 'Dashboard demo',
//           },
//         },
//       },
//       widgetSlug: 'collection-query',
//       width: 'medium',
//     },
//     // These intentionally stale widget configs simulate persisted JSON after migrations.
//     {
//       data: {
//         limit: 3,
//         relatedCollection: 'archived-posts',
//         sortDirection: 'desc',
//         sortField: 'updatedAt',
//         title: 'Missing collection',
//       },
//       widgetSlug: 'collection-query',
//       width: 'x-small',
//     } as unknown as WidgetInstance,
//     {
//       data: {
//         limit: 3,
//         relatedCollection: 'tickets',
//         sortDirection: 'desc',
//         sortField: 'assignee',
//         title: 'Non-sortable sort field',
//       },
//       widgetSlug: 'collection-query',
//       width: 'x-small',
//     },
//     {
//       data: {
//         limit: 3,
//         relatedCollection: 'events',
//         sortDirection: 'asc',
//         sortField: 'startDate',
//         title: 'Missing filter field',
//         where: {
//           visibility: {
//             equals: 'public',
//           },
//         },
//       },
//       widgetSlug: 'collection-query',
//       width: 'x-small',
//     },
//     {
//       data: {
//         limit: 3,
//         relatedCollection: 'revenue',
//         sortDirection: 'desc',
//         sortField: 'total',
//         title: 'Multiple stale fields',
//         where: {
//           channel: {
//             equals: 'enterprise',
//           },
//         },
//       },
//       widgetSlug: 'collection-query',
//       width: 'x-small',
//     },
//     // Sorts by a nested group field (`details.priority`) to exercise dot-path
//     // sorting/filtering in the widget.
//     {
//       data: {
//         limit: 5,
//         relatedCollection: 'events',
//         sortDirection: 'desc',
//         sortField: 'details.priority',
//         title: 'Events by priority',
//         where: {
//           location: {
//             equals: 'Nested field demo',
//           },
//         },
//       },
//       widgetSlug: 'collection-query',
//       width: 'medium',
//     },
//   ]
//
//   baseWidgets.push(...collectionQueryWidgets)
//
//   return baseWidgets
// }
fn default_layout(_: Req) -> Result<Vec<WidgetInstance>> {
    Err(Error::not_implemented("dashboard/config.ts:33"))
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
