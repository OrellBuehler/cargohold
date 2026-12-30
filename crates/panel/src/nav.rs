use cargohold_contracts::{
    Avatar, Document, Element, Label, Node, RenderTab, RenderedComponent, Req, Result, Value,
    VisibleEntities, json,
};
use indexmap::IndexMap;
use serde::Deserialize;

use crate::{
    component::{self, Props},
    context::Context,
    hierarchy_tab, preferences,
    route::Route,
};

pub(crate) const COLLECTIONS_TAB: &str = "nav";
const HIERARCHY_TAB: &str = "@payloadcms/ui/rsc#HierarchySidebarTabServer";

pub(crate) struct Tab<'a> {
    pub(crate) slug: &'a str,
    config: &'a Value,
}

pub(crate) fn tabs(req: &Req) -> Vec<Tab<'_>> {
    let sidebar = req.cms.config.admin.components.get("sidebar");
    let items = sidebar.and_then(|sidebar| sidebar.get("tabs")?.get("items")?.as_array());
    let items = items.into_iter().flatten();
    items
        .filter(|tab| tab.get("disabled") != Some(&Value::Bool(true)))
        .filter_map(|config| {
            let slug = config.get("slug")?.as_str()?;
            Some(Tab { slug, config })
        })
        .collect()
}

impl Tab<'_> {
    async fn content(&self, req: &Req, params: &Document, props: &Props) -> Node {
        let content = self.config.get("components");
        let content = content.and_then(|components| components.get("Content"));
        let value = |path: &str| content?.pointer(path)?.as_str();
        if value("/path") == Some(HIERARCHY_TAB)
            && let Some(slug) = value("/clientProps/hierarchyCollectionSlug")
        {
            return hierarchy_tab::render(req, slug, params).await;
        }
        component::render(content, props)
    }

    fn icon(&self, props: &Props) -> Node {
        let components = self.config.get("components");
        component::render(
            components.and_then(|components| components.get("Icon")),
            props,
        )
    }
}

pub(crate) fn text(value: Option<&Value>, req: &Req) -> Option<String> {
    let value = value?;
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Object(_) => {
            let languages = IndexMap::<String, String>::deserialize(value).ok()?;
            Label::Languages(languages).resolve(&req.i18n)
        }
        _ => None,
    }
}

async fn preferences(req: &Req) -> Result<Document> {
    let keys = [preferences::NAV, preferences::NAV_ACTIVE_TAB];
    let stored = preferences::load(req, &keys).await?;
    let value = |key: &str, name: &str| {
        let value = stored.get(key)?.get(name)?;
        (!value.is_null()).then(|| value.clone())
    };
    let mut preferences = Document::new();
    if let Some(tab) = value(preferences::NAV_ACTIVE_TAB, "activeTab") {
        preferences.insert("activeTab".into(), tab);
    }
    let groups = value(preferences::NAV, "groups").unwrap_or_else(|| json!({}));
    preferences.insert("groups".into(), groups);
    let open = value(preferences::NAV, "open").unwrap_or(true.into());
    preferences.insert("open".into(), open);
    Ok(preferences)
}

pub(crate) struct Template {
    pub(crate) props: Props,
    pub(crate) actions: Vec<Node>,
}

pub(crate) async fn template(
    req: &Req,
    route: &Route,
    visible: &VisibleEntities,
) -> Result<Template> {
    let admin = &req.cms.config.admin;
    let own = |key: &str| admin.components.get(key);
    let short_props = component::props([
        ("documentSubViewType", json!(route.sub_view).into()),
        ("viewType", view_type(route)),
    ]);
    let mut props = short_props.clone();
    props.insert("visibleEntities".into(), json!(visible).into());

    let mut actions = IndexMap::new();
    for action in route.actions.iter().filter_map(component::parse) {
        let key = match &action {
            cargohold_contracts::Component::Path(path) => path.clone(),
            cargohold_contracts::Component::WithProps(config) => config.path.clone(),
            cargohold_contracts::Component::Disabled => continue,
        };
        actions.insert(key, component::node(&action, &props));
    }

    let default_nav = default_nav(req, &props, &short_props).await?.into();
    let nav = match own("Nav").and_then(component::parse) {
        Some(nav) => component::node_or(&nav, &props, default_nav),
        None => default_nav,
    };
    let mut template = Props::new();
    if let Some(header) = own("header").and_then(component::parse) {
        template.insert("header".into(), component::node(&header, &props));
    }
    template.insert("nav".into(), nav);
    Ok(Template {
        props: template,
        actions: actions.into_values().collect(),
    })
}

pub(crate) async fn render_tab(context: &Context, args: &RenderTab) -> RenderedComponent {
    let req = &context.req;
    let tab = tabs(req).into_iter().find(|tab| tab.slug == args.tab_slug);
    let params = args.search_params.clone();
    let params = params.unwrap_or_else(|| Document::clone(&req.query));
    let props = component::props([("searchParams", params.clone().into())]);
    let component = match tab {
        Some(tab) => tab.content(req, &params, &props).await,
        None => Node::default(),
    };
    RenderedComponent { component }
}

fn view_type(route: &Route) -> Node {
    match route.view_type.as_str() {
        "" => Node::default(),
        view_type => view_type.into(),
    }
}

async fn default_nav(req: &Req, props: &Props, short_props: &Props) -> Result<Element> {
    let admin = &req.cms.config.admin;
    let own = |key: &str| admin.components.get(key);
    let mut nav = component::panel("DefaultNav");
    let mut set = |name: &str, node: Node| {
        if !component::is_empty(&node) {
            nav.props.insert(name.into(), node);
        }
    };
    for name in ["beforeNav", "beforeNavLinks", "afterNavLinks", "afterNav"] {
        set(name, component::render(own(name), short_props));
    }
    set(
        "settingsMenu",
        component::render(own("settingsMenu"), short_props),
    );
    if let Avatar::Custom { component } = &admin.avatar {
        set("CustomAvatar", component::node(component, &Props::new()));
    }
    let logout = own("logout").and_then(|logout| logout.get("Button"));
    set("CustomLogoutButton", component::render(logout, props));
    set("settingsItemGroups", settings_groups(req, props));

    let preferences = preferences(req).await?;
    let own_tabs = tabs(req);
    if !own_tabs.is_empty() {
        let order =
            own("sidebar").and_then(|sidebar| sidebar.get("tabs")?.get("order")?.as_array());
        let position = |slug: &str| {
            let order = order.map(Vec::as_slice).unwrap_or_default();
            order
                .iter()
                .position(|entry| entry == slug)
                .unwrap_or(order.len())
        };
        let mut all: Vec<_> = std::iter::once(None)
            .chain(own_tabs.iter().map(Some))
            .collect();
        let slug_of =
            |tab: &Option<&Tab<'_>>| tab.map_or(COLLECTIONS_TAB, |tab| tab.slug).to_owned();
        all.sort_by_key(|tab| position(&slug_of(tab)));
        let saved = preferences.get("activeTab").and_then(Value::as_str);
        let active = all
            .iter()
            .find(|tab| Some(slug_of(tab).as_str()) == saved)
            .or(all.first())
            .map(slug_of)
            .unwrap_or_default();
        let mut content = match own_tabs.iter().find(|tab| tab.slug == active) {
            Some(tab) => Some(tab.content(req, &req.query, short_props).await),
            None => None,
        };
        let entries = all.iter().map(|tab| {
            let Some(tab) = tab else {
                return Node::object([("slug", COLLECTIONS_TAB)]);
            };
            let label = text(tab.config.get("label"), req);
            let mut entry = Props::from([
                ("slug".into(), tab.slug.into()),
                (
                    "label".into(),
                    label.unwrap_or_else(|| tab.slug.into()).into(),
                ),
                ("icon".into(), tab.icon(short_props)),
            ]);
            if tab.slug == active {
                entry.insert("content".into(), content.take().unwrap_or_default());
            }
            Node::object(entry)
        });
        set("tabs", entries.collect());
        if active != COLLECTIONS_TAB {
            set("activeTab", active.into());
        }
    }
    set("navPreferences", preferences.into());
    Ok(nav)
}

fn settings_groups(req: &Req, props: &Props) -> Node {
    let items = req.cms.config.admin.components.get("userMenuSettingsItems");
    let items = items.and_then(Value::as_array).into_iter().flatten();
    let mut groups = IndexMap::<Option<String>, Vec<Node>>::new();
    let mut ungrouped = Vec::new();
    for item in items {
        match item.get("items").and_then(Value::as_array) {
            Some(group) => {
                let rendered = group
                    .iter()
                    .filter_map(component::parse)
                    .map(|component| component::node(&component, props));
                let label = text(item.get("group"), req);
                groups.entry(label).or_default().extend(rendered);
            }
            None => ungrouped
                .extend(component::parse(item).map(|component| component::node(&component, props))),
        }
    }
    groups.retain(|_, items| !items.is_empty());
    let grouped = groups.into_iter().map(|(label, items)| {
        let mut group = Props::from([("items".into(), items.into_iter().collect())]);
        if let Some(label) = label {
            group.insert("group".into(), label.into());
        }
        Node::object(group)
    });
    let rest = (!ungrouped.is_empty())
        .then(|| Node::object([("items", ungrouped.into_iter().collect::<Node>())]));
    grouped.chain(rest).collect()
}
