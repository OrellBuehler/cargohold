pub(crate) mod activity;
mod query;

use cargohold_contracts::{
    BoxFuture, DashboardLayout, DefaultLayoutResult, Document, DocumentLocks, Field, FieldKind,
    Find, Node, RenderWidget, RenderedComponent, RenderedWidget, Req, Result, Select, Toggle, User,
    Value, Widget, WidgetItem, WidgetWidth, field, json,
};
use cargohold_fields::js::to_text;
use cargohold_hooks::join_all;
use serde::Deserialize;

use crate::{
    client_config::static_label,
    component::{self, Props, panel, ui},
    context::Context,
    locking::LOCKS,
    preferences,
};

fn object(value: Option<&Value>) -> Document {
    value
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn in_locale(data: &Document, locale: &str, fields: &[Field]) -> Document {
    let mut result = Document::new();
    for field in fields {
        match (&field.kind, field.name()) {
            (FieldKind::Tabs(tabs), _) => {
                for tab in &tabs.tabs {
                    match tab.name() {
                        Some(name) => {
                            let inner = object(data.get(name));
                            let inner = in_locale(&inner, locale, tab.fields());
                            result.insert(name.into(), inner.into());
                        }
                        None => result.extend(in_locale(data, locale, tab.fields())),
                    }
                }
            }
            (FieldKind::Ui(_), _) => {}
            (_, None) => result.extend(in_locale(data, locale, field.fields())),
            (FieldKind::Group(_) | FieldKind::Array(_), Some(name)) => {
                let inner = in_locale(&object(data.get(name)), locale, field.fields());
                result.insert(name.into(), inner.into());
            }
            (_, Some(name)) => {
                let value = match data.get(name) {
                    Some(Value::Object(locales)) if field.localized => locales.get(locale),
                    value => value,
                };
                if let Some(value) = value {
                    result.insert(name.into(), value.clone());
                }
            }
        }
    }
    result
}

fn display_name(req: &Req, user: Option<&User>) -> Option<String> {
    let user = user?;
    let slug = req.cms.config.admin.user.as_deref()?;
    let collection = req.cms.config.collection(slug);
    let title = collection.and_then(|users| users.admin.use_as_title.as_deref());
    let keys = [title, Some("username"), Some("email"), Some("id")];
    keys.into_iter()
        .flatten()
        .find_map(|key| match user.get(key)? {
            Value::String(text) => Some(text.trim().to_owned()).filter(|text| !text.is_empty()),
            number @ Value::Number(_) => Some(to_text(number)),
            _ => None,
        })
}

async fn locked_globals(req: &Req) -> Result<Vec<Value>> {
    let config = &req.cms.config;
    if config.globals.is_empty() || config.collection(LOCKS).is_none() {
        return Ok(Vec::new());
    }
    let find = Find::new(LOCKS)
        .depth(1)
        .pagination(false)
        .select(Select::include(["globalSlug", "updatedAt", "user"]))
        .filter(field("globalSlug").exists(true));
    let locks = req.cms.operations.read.find(req.clone(), find).await?.docs;
    let globals = config.globals.iter().filter_map(|global| {
        let lock = locks.iter().find(|lock| {
            lock.get("globalSlug")
                .is_some_and(|slug| *slug == global.slug)
        })?;
        let duration = match &global.lock_documents {
            Toggle::Enabled(locks) => locks.duration,
            _ => DocumentLocks::default().duration,
        };
        Some(json!({
            "slug": global.slug,
            "data": {
                "_isLocked": true,
                "_lastEditedAt": lock.get("updatedAt"),
                "_userEditing": lock.get("user").and_then(|user| user.get("value")),
            },
            "lockDuration": duration,
        }))
    });
    Ok(globals.collect())
}

async fn widget(context: &Context, widget: &Widget, data: Document) -> Result<Node> {
    let req = &context.req;
    let Some(name) = component::name(&widget.component) else {
        return Ok(Node::default());
    };
    Ok(match name.strip_prefix("@cargohold/panel#") {
        Some("WelcomeWidget") => {
            let name = display_name(req, context.user.as_ref());
            panel("WelcomeWidget")
                .prop("displayName", json!(name))
                .into()
        }
        Some("CollectionCards") => {
            let mut cards = panel("CollectionCards");
            let locked = locked_globals(req).await?;
            if !locked.is_empty() {
                cards = cards.prop("globalData", locked);
            }
            cards.into()
        }
        Some("ActivityWidget") => activity::widget(req, &data).await.into(),
        Some("CollectionQueryWidget") => query::widget(req, &data).await.into(),
        Some("UploadDropzoneWidget") => {
            let excluded = data.get("excludedCollections").cloned();
            let props =
                component::props([("excludedCollections", excluded.unwrap_or_default().into())]);
            panel("UploadDropzoneWidget").props(props).into()
        }
        _ => {
            let props = Props::from([
                ("widgetData".into(), data.into()),
                ("widgetSlug".into(), widget.slug.as_str().into()),
            ]);
            component::node(&widget.component, &props)
        }
    })
}

fn widgets(req: &Req) -> &[Widget] {
    &req.cms.config.admin.dashboard.widgets
}

fn localized(req: &Req, widget: &Widget, data: Option<Document>) -> Document {
    let data = data.unwrap_or_default();
    if widget.fields.is_empty() {
        return data;
    }
    let locale = req.locale.as_ref().map_or("en", |locale| locale.as_str());
    in_locale(&data, locale, &widget.fields)
}

async fn default_items(req: &Req) -> Result<Vec<WidgetItem>> {
    let instances = match &req.cms.config.admin.dashboard.default_layout {
        Some(DashboardLayout::Fixed(layout)) => layout.clone(),
        Some(DashboardLayout::Function(layout)) => layout.call(req.clone()).await?,
        None => Vec::new(),
    };
    let items = instances.into_iter().enumerate().map(|(index, instance)| {
        let slug = &instance.widget_slug;
        let widget = widgets(req).iter().find(|widget| widget.slug == *slug);
        WidgetItem {
            id: format!("{slug}-{index}"),
            data: instance.data,
            max_width: widget
                .and_then(|widget| widget.max_width)
                .unwrap_or(WidgetWidth::Full),
            min_width: widget
                .and_then(|widget| widget.min_width)
                .unwrap_or(WidgetWidth::XSmall),
            width: instance.width,
        }
    });
    Ok(items.collect())
}

async fn render_items(context: &Context, items: Vec<WidgetItem>) -> Result<Vec<RenderedWidget>> {
    let req = &context.req;
    let rendered = items.into_iter().map(|item| {
        Box::pin(async move {
            let slug = item.id.rsplit_once('-').map_or("", |(slug, _)| slug);
            let found = widgets(req).iter().find(|widget| widget.slug == slug);
            let component = match found {
                Some(found) => {
                    let data = localized(req, found, item.data.clone());
                    widget(context, found, data).await?
                }
                None => Node::default(),
            };
            Ok(RenderedWidget { component, item })
        }) as BoxFuture<'_, _>
    });
    join_all(rendered).await
}

pub(crate) async fn default_layout(context: &Context) -> Result<DefaultLayoutResult> {
    let items = default_items(&context.req).await?;
    let layout = render_items(context, items).await?;
    Ok(DefaultLayoutResult { layout })
}

fn message(text: String, background: &str, border: &str, color: &str) -> Node {
    let style = json!({
        "background": background,
        "border": format!("var(--stroke-width-small) solid {border}"),
        "borderRadius": "var(--radius-medium)",
        "color": color,
        "padding": "var(--spacer-3)",
        "textAlign": "center",
    });
    cargohold_contracts::Element::new("div")
        .prop("style", style)
        .prop("children", text)
        .into()
}

pub(crate) async fn render_widget(context: &Context, args: RenderWidget) -> RenderedComponent {
    let req = &context.req;
    let slug = &args.widget_slug;
    let Some(found) = widgets(req).iter().find(|widget| widget.slug == *slug) else {
        return RenderedComponent {
            component: message(
                format!("Widget \"{slug}\" not found"),
                "var(--color-bg-secondary)",
                "var(--color-border)",
                "var(--color-text)",
            ),
        };
    };
    let data = localized(req, found, args.widget_data);
    let component = widget(context, found, data).await.unwrap_or_else(|error| {
        tracing::error!("Error rendering widget \"{slug}\": {error}");
        message(
            "Error loading widget".into(),
            "var(--color-bg-danger-tertiary)",
            "var(--color-border-danger)",
            "var(--color-text-danger)",
        )
    });
    RenderedComponent { component }
}

async fn saved_items(req: &Req) -> Result<Option<Vec<WidgetItem>>> {
    let saved = preferences::get(req, preferences::DASHBOARD_LAYOUT).await?;
    let layouts = saved
        .as_ref()
        .and_then(|saved| saved.get("layouts")?.as_array());
    Ok(layouts.map(|layouts| {
        let items = layouts.iter();
        items
            .filter_map(|item| WidgetItem::deserialize(item).ok())
            .collect()
    }))
}

pub(crate) async fn view(context: &Context) -> Result<Node> {
    let req = &context.req;
    let admin = &req.cms.config.admin;
    let own = |key: &str| admin.components.get(key);
    let views = own("views").and_then(|views| views.get("dashboard")?.get("Component"));
    let content = match views.and_then(component::parse) {
        Some(custom) => {
            let locale = req.locale.as_ref().map(|locale| locale.as_str());
            let locale = req
                .cms
                .config
                .localization
                .as_ref()
                .and_then(|localization| localization.locale(locale?));
            component::node(
                &custom,
                &component::props([("locale", json!(locale).into())]),
            )
        }
        None => {
            let items = match saved_items(req).await? {
                Some(items) => items,
                None => default_items(req).await?,
            };
            let layout = render_items(context, items).await?;
            let layout = layout
                .into_iter()
                .map(|RenderedWidget { component, item }| {
                    Node::object([("component", component), ("item", json!(item).into())])
                });
            let widgets = widgets(req).iter().map(|widget| {
                let mut client = json!({
                    "slug": widget.slug,
                    "maxWidth": widget.max_width,
                    "minWidth": widget.min_width,
                    "label": widget.label.as_ref().map(|label| static_label(label, &req.i18n)),
                });
                if let Some(client) = client.as_object_mut() {
                    client.retain(|_, value| !value.is_null());
                }
                client
            });
            let mut dashboard = panel("DefaultDashboard")
                .prop("layout", layout.collect::<Node>())
                .prop("widgets", widgets.collect::<Value>());
            for name in ["beforeDashboard", "afterDashboard"] {
                let rendered = component::render(own(name), &Props::new());
                if !component::is_empty(&rendered) {
                    dashboard = dashboard.prop(name, rendered);
                }
            }
            dashboard.into()
        }
    };
    let hydrate = ui("HydrateAuthProvider").prop("permissions", json!(context.permissions));
    let step_nav = ui("SetStepNav").prop("nav", json!([]));
    Ok([hydrate.into(), step_nav.into(), content]
        .into_iter()
        .collect())
}
