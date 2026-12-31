use std::sync::Arc;

use cargohold_contracts::{
    Component, ComponentDataArgs, Document, Element, EntityConfig, FallbackLocale, HasFirstUser,
    Hidden, HiddenArgs, Node, PageAnswer, PageArgs, PageView, RenderDocument, RenderList, Req,
    Result, TemplateType, Value, VerifyEmail, VisibleEntities, json,
};
use cargohold_http::log_error;
use tracing::error;

use crate::{
    account,
    client_config::ClientConfigs,
    component::{self, Props, panel, ui},
    component_data,
    context::{Context, chosen_locale},
    dashboard,
    document::{DocumentPage, Outcome},
    layout::filter_locales,
    list::ListPage,
    meta,
    nav::{self, Template},
    preferences,
    route::{self, Route, View},
    url,
};

pub(crate) struct Page<'a> {
    pub(crate) context: Context,
    pub(crate) route: Route,
    pub(crate) current: String,
    pub(crate) segments: Vec<String>,
    pub(crate) search_params: &'a Document,
    pub(crate) visible: VisibleEntities,
}

pub(crate) enum Rendered {
    View(Node),
    Redirect(String),
    NotFound,
}

fn redirect(url: impl Into<String>) -> Result<PageAnswer> {
    Ok(PageAnswer::Redirect { url: url.into() })
}

pub(crate) fn visible_entities(req: &Req) -> VisibleEntities {
    let config = &req.cms.config;
    let is_visible = |hidden: &Option<Hidden>| match hidden {
        Some(Hidden::Always(is_hidden)) => !is_hidden,
        Some(Hidden::Function(function)) => {
            let user = req.user.clone();
            !function.call(HiddenArgs { user })
        }
        None => true,
    };
    let collections = config.collections.iter();
    let globals = config.globals.iter();
    VisibleEntities {
        collections: collections
            .filter(|collection| is_visible(&collection.admin.hidden))
            .map(|collection| collection.slug.clone())
            .collect(),
        globals: globals
            .filter(|global| is_visible(&global.admin.hidden))
            .map(|global| global.slug.clone())
            .collect(),
    }
}

fn auth_redirect(req: &Req, route: &str, search_params: &Document) -> String {
    let config = &req.cms.config;
    let mut params = search_params.clone();
    params.shift_remove("redirect");
    let mut target = String::new();
    if route != config.routes.admin {
        target.push_str(route);
        if config.trailing_slash && !target.ends_with('/') {
            target.push('/');
        }
    }
    target.push_str(&url::query_string(&params));
    let routes = &config.admin.routes;
    let to = if req.user.is_some() {
        &routes.unauthorized
    } else {
        &routes.login
    };
    let to = url::admin(config, to);
    if target.is_empty() {
        return to;
    }
    let separator = if to.contains('?') { '&' } else { '?' };
    format!("{to}{separator}redirect={}", url::encode(&target))
}

pub(crate) async fn page(configs: &ClientConfigs, req: Req, args: PageArgs) -> Result<PageAnswer> {
    let PageArgs {
        segments,
        search_params,
    } = args;
    let config = req.cms.config.clone();
    let admin_url = url::admin(&config, "");
    let path = if segments.is_empty() {
        String::new()
    } else {
        format!("/{}", segments.join("/"))
    };
    let current_url = url::admin(&config, &path);
    let current = url::without_trailing_slash(&current_url).to_owned();
    let group = segments.first().map(String::as_str);
    if let ([group], "collections" | "globals") = (&segments[..], group.unwrap_or_default())
        && route::custom_view(&config, &format!("/{group}")).is_none()
    {
        return redirect(admin_url);
    }

    let query = url::query_string(&search_params);
    let query = cargohold_http::parse_query(query.trim_start_matches('?'));
    let req = req.with(|parts| {
        parts.query = Arc::new(query.clone());
        parts.fallback_locale = Some(FallbackLocale::Disabled);
    });
    let locale = chosen_locale(&req, &query).await?;
    let context = Context::new(req, locale).await?;
    let req = context.req.clone();

    let is_unknown = match segments.get(1) {
        Some(slug) => match group {
            Some("collections") => config.collection(slug).is_none(),
            Some("globals") => config.global(slug).is_none(),
            _ => false,
        },
        None => false,
    };
    if is_unknown {
        return not_found(configs, context, &segments, &current).await;
    }
    if !context.permissions.can_access_admin
        && !route::is_public(&config, &current)
        && !route::is_custom(&config, &current)
    {
        return redirect(auth_redirect(&req, &current, &search_params));
    }

    let list_preferences = match (group, &segments[..]) {
        (Some("collections"), [_, slug]) => {
            preferences::get(&req, &format!("collection-{slug}")).await?
        }
        _ => None,
    };
    let route = route::find(
        &req,
        &current,
        &segments,
        &search_params,
        list_preferences.as_ref(),
    );
    let user_slug = config.admin.user.clone().unwrap_or_default();
    let has_user = req.user.is_some() || {
        let args = HasFirstUser::new(user_slug.as_str());
        let auth = &req.cms.operations.auth;
        auth.has_first_user(req.clone(), args).await?
    };
    if route.is_missing() {
        if req.user.is_some() {
            return not_found(configs, context, &segments, &current).await;
        }
        if has_user {
            return redirect(admin_url);
        }
    }
    let users = config.collection(&user_slug);
    let has_local_strategy = users
        .and_then(|users| users.auth.get())
        .is_none_or(|auth| !auth.disable_local_strategy.is_enabled());
    let first_user_url = url::admin(&config, &config.admin.routes.create_first_user);
    let is_first_user = current == url::without_trailing_slash(&first_user_url);
    if is_first_user && (!has_local_strategy || has_user) {
        return redirect(admin_url);
    }
    if !has_user && !is_first_user && has_local_strategy {
        return redirect(first_user_url);
    }
    if route.is_missing() {
        return redirect(admin_url);
    }

    let mut client_config = if is_first_user {
        Value::clone(&*configs.full(&req.cms, &req.i18n))
    } else {
        configs.for_user(&req)
    };
    filter_locales(&req, &mut client_config).await?;
    if let (Some(codes), Some(locale)) = (
        client_config
            .get("localization")
            .and_then(|localization| localization.get("localeCodes")?.as_array()),
        &req.locale,
    ) && !codes.iter().any(|code| code == locale.as_str())
    {
        let default = &client_config["localization"]["defaultLocale"];
        let allowed = if codes.contains(default) {
            Some(default)
        } else {
            codes.first()
        };
        let mut params = search_params.clone();
        params.insert("locale".into(), allowed.cloned().unwrap_or_default());
        return redirect(format!("{current_url}{}", url::query_string(&params)));
    }

    let visible = visible_entities(&req);
    let page = Page {
        context,
        route,
        current,
        segments,
        search_params: &search_params,
        visible,
    };
    let (template, leave) = page.template().await?;
    if let Some(url) = leave {
        return redirect(url);
    }
    let mut view = match page.render().await? {
        Rendered::View(view) => view,
        Rendered::Redirect(url) => return redirect(url),
        Rendered::NotFound => {
            return not_found(configs, page.context, &page.segments, &page.current).await;
        }
    };
    if let Some(url) = component_data::load(&page.component_data_args(), vec![&mut view]).await? {
        return redirect(url);
    }
    let answer = page.answer(client_config, view, template);
    Ok(PageAnswer::View(Box::new(answer)))
}

impl Page<'_> {
    fn component_data_args(&self) -> ComponentDataArgs {
        let route = &self.route;
        ComponentDataArgs {
            req: self.context.req.clone(),
            collection_slug: route.collection.as_ref().map(|one| one.slug.clone()),
            global_slug: route.global.as_ref().map(|one| one.slug.clone()),
            id: route.id.clone(),
            view_type: (!route.view_type.is_empty()).then(|| route.view_type.clone()),
        }
    }

    async fn template(&self) -> Result<(Option<Template>, Option<String>)> {
        let Route {
            custom, template, ..
        } = &self.route;
        let has_template =
            *template == Some(TemplateType::Default) || (custom.is_some() && template.is_none());
        if !has_template {
            return Ok((None, None));
        }
        let mut template = nav::template(&self.context.req, &self.route, &self.visible).await?;
        let nodes = template.props.values_mut().chain(&mut template.actions);
        let leave = component_data::load(&self.component_data_args(), nodes.collect()).await?;
        Ok((Some(template), leave))
    }

    fn answer(self, client_config: Value, view: Node, template: Option<Template>) -> PageView {
        let Context {
            req,
            user,
            permissions,
        } = &self.context;
        let route = &self.route;
        let mut answer = PageView::new(view, route.view_type.as_str());
        answer.client_config = client_config;
        answer.locale = req.locale.as_ref().map(|locale| locale.as_str().into());
        answer.meta = meta::page(req, route, &self.current, &self.segments);
        answer.route_params = route.params(&self.segments);
        answer.template_type = route.template;
        answer.collection_slug = route
            .collection
            .as_ref()
            .map(|collection| collection.slug.clone());
        answer.global_slug = route.global.as_ref().map(|global| global.slug.clone());
        answer.document_sub_view_type = route.sub_view.map(str::to_owned);
        if permissions.can_access_admin {
            answer.collection_icons = Some(collection_icons(req));
        }
        if let Some(template) = template {
            answer.template_props = template.props;
            answer.view_actions = template.actions;
            answer.permissions = permissions.clone();
            answer.user.clone_from(user);
        }
        if route.template != Some(TemplateType::Default) {
            answer.template_class_name.clone_from(&route.class_name);
        }
        answer.visible_entities = self.visible;
        answer
    }

    async fn render(&self) -> Result<Rendered> {
        let req = &self.context.req;
        let config = &req.cms.config;
        let admin = &config.admin;
        let own = |name: &str| admin.components.get(name);
        let route = &self.route;
        let custom = route.custom.as_ref();
        let has_props = matches!(
            route.view,
            Some(
                View::CreateFirstUser
                    | View::Forgot
                    | View::Inactivity
                    | View::Login
                    | View::Logout
                    | View::Unauthorized
            )
        );
        if let Some(custom) = custom.filter(|_| !has_props) {
            let standard = match route.view {
                Some(View::Account) => account::account(&self.context).await?,
                _ => None,
            };
            let standard = standard.unwrap_or_else(|| ui("NotFoundClient").into());
            return Ok(Rendered::View(self.custom_view(
                custom,
                Props::new(),
                standard,
            )));
        }
        let leaves = req.user.is_some() && custom.is_none();
        let view: Element = match route.view {
            Some(View::Login) => {
                if leaves {
                    return Ok(Rendered::Redirect(self.redirect_target()));
                }
                let mut login = panel("LoginView");
                if let Some(logo) = logo(req) {
                    login = login.prop("Logo", logo);
                }
                for name in ["beforeLogin", "afterLogin"] {
                    let rendered = component::render(own(name), &Props::new());
                    if !component::is_empty(&rendered) {
                        login = login.prop(name, rendered);
                    }
                }
                if let Some(prefill) = admin.auto_login.get().filter(|login| login.prefill_only) {
                    let prefill = [
                        ("prefillEmail", &prefill.email),
                        ("prefillPassword", &prefill.password),
                        ("prefillUsername", &prefill.username),
                    ];
                    for (name, value) in prefill {
                        if let Some(value) = value {
                            login = login.prop(name, value.as_str());
                        }
                    }
                }
                login
            }
            Some(view @ (View::Logout | View::Inactivity)) => {
                let is_inactive = view == View::Inactivity;
                if is_inactive && leaves {
                    return Ok(Rendered::Redirect(self.redirect_target()));
                }
                let mut logout = panel("LogoutView");
                if is_inactive {
                    logout = logout.prop("inactivity", true);
                }
                if let Some(user) = &req.user {
                    let user = json!({ "id": user.get("id"), "collection": user.collection() });
                    logout = logout.prop("user", user);
                }
                logout
            }
            Some(View::Forgot) => panel("ForgotPasswordView"),
            Some(View::Reset) => {
                let token = route.token.clone().unwrap_or_default();
                panel("ResetPassword").prop("token", token)
            }
            Some(View::Unauthorized) => panel("UnauthorizedView"),
            Some(View::Verify) => self.verify().await?,
            Some(View::Account) => {
                let view = account::account(&self.context).await?;
                return Ok(view.map_or(Rendered::NotFound, Rendered::View));
            }
            Some(View::CreateFirstUser) => {
                let Some(view) = account::create_first_user(&self.context).await? else {
                    return Ok(Rendered::NotFound);
                };
                view
            }
            Some(View::Dashboard) => {
                return Ok(Rendered::View(dashboard::view(&self.context).await?));
            }
            Some(View::Document) => return self.document().await,
            Some(View::List | View::Trash | View::Hierarchy) => return self.list().await,
            _ => ui("NotFoundClient"),
        };
        Ok(Rendered::View(match custom {
            Some(custom) => self.custom_view(custom, view.props.clone(), view.into()),
            None => view.into(),
        }))
    }

    async fn list(&self) -> Result<Rendered> {
        let Some(collection) = &self.route.collection else {
            return Ok(Rendered::NotFound);
        };
        let page = ListPage {
            context: &self.context,
            collection: collection.clone(),
            visible: &self.visible,
            view_type: &self.route.view_type,
            query: Document::clone(&self.context.req.query),
            search_params: self.search_params,
            options: RenderList::new(collection.slug.as_str()).enable_row_selections(true),
        };
        Ok(match page.render().await {
            Ok(view) => view.map_or(Rendered::NotFound, Rendered::View),
            Err(error) => {
                error!("the list could not be shown: {error}");
                Rendered::View(Node::default())
            }
        })
    }

    async fn document(&self) -> Result<Rendered> {
        let route = &self.route;
        let entity = match (&route.collection, &route.global) {
            (Some(collection), _) => EntityConfig::Collection(collection.clone()),
            (None, Some(global)) => EntityConfig::Global(global.clone()),
            (None, None) => return Ok(Rendered::NotFound),
        };
        let page = DocumentPage {
            req: self.context.req.clone(),
            permissions: &self.context.permissions,
            options: RenderDocument::new(entity.slug()),
            entity,
            id: route.id.clone(),
            segments: &self.segments,
            visible: Some(&self.visible),
            view_type: &route.view_type,
            sub_view: route.sub_view,
            search_params: self.search_params,
        };
        Ok(match page.render().await {
            Ok(Outcome::View { node, .. }) => Rendered::View(node),
            Ok(Outcome::Redirect(url)) => Rendered::Redirect(url),
            Ok(Outcome::NotFound) => Rendered::NotFound,
            Err(error) => {
                log_error(&self.context.req, &error);
                Rendered::View(Node::default())
            }
        })
    }

    fn redirect_target(&self) -> String {
        let admin = &self.context.req.cms.config.routes.admin;
        url::safe_redirect(self.search_params.get("redirect"), admin).into()
    }

    fn custom_view(&self, component: &Component, mut props: Props, standard: Node) -> Node {
        let route = &self.route;
        let slug = |slug: Option<&String>| json!(slug).into();
        props.extend(component::props([
            (
                "collectionSlug",
                slug(route.collection.as_ref().map(|collection| &collection.slug)),
            ),
            ("docID", json!(route.id).into()),
            ("documentSubViewType", json!(route.sub_view).into()),
            (
                "globalSlug",
                slug(route.global.as_ref().map(|global| &global.slug)),
            ),
            (
                "viewType",
                json!((!route.view_type.is_empty()).then_some(&route.view_type)).into(),
            ),
        ]));
        if let Some(logo) = logo(&self.context.req) {
            props.insert("CustomLogo".into(), logo);
        }
        component::node_or(component, &props, standard)
    }

    async fn verify(&self) -> Result<Element> {
        let req = &self.context.req;
        let slug = self.segments.first().cloned().unwrap_or_default();
        let token = self.route.token.clone().unwrap_or_default();
        let auth = &req.cms.operations.auth;
        let args = VerifyEmail::new(slug, token);
        let mut view = panel("Verify");
        if auth.verify_email(req.clone(), args).await.is_err() {
            let error = req.t("authentication:verificationFailedRequestNew");
            view = view.prop("error", error);
        }
        if let Some(logo) = logo(req) {
            view = view.prop("Logo", logo);
        }
        Ok(view)
    }
}

fn logo(req: &Req) -> Option<Node> {
    let graphics = req.cms.config.admin.components.get("graphics")?;
    let logo = component::parse(graphics.get("Logo")?)?;
    Some(component::node(&logo, &Props::new()))
}

fn collection_icons(req: &Req) -> Node {
    const BUILT_IN: [&str; 3] = [
        "@payloadcms/ui#DiagramIcon",
        "@payloadcms/ui#FolderIcon",
        "@payloadcms/ui#TagIcon",
    ];
    let collections = req.cms.config.collections.iter();
    Node::map(collections.filter_map(|collection| {
        let icon = collection.admin.components.get("Icon")?;
        if let Some(name) = icon.as_str().filter(|name| BUILT_IN.contains(name)) {
            return Some((collection.slug.clone(), name.into()));
        }
        let icon = component::parse(icon)?;
        let sized = |size: i64, variant: &str| {
            let props = component::props([("size", size.into()), ("sizeVariant", variant.into())]);
            component::node(&icon, &props)
        };
        let mut variants = Props::from([("default".into(), sized(24, "default"))]);
        if collection.hierarchy.is_enabled() {
            variants.insert("small".into(), sized(16, "small"));
        }
        Some((collection.slug.clone(), Node::object(variants)))
    }))
}

async fn not_found(
    configs: &ClientConfigs,
    context: Context,
    segments: &[String],
    current: &str,
) -> Result<PageAnswer> {
    let is_allowed = context.req.user.is_some() && context.permissions.can_access_admin;
    let page = Page {
        visible: visible_entities(&context.req),
        route: Route {
            template: is_allowed.then_some(TemplateType::Default),
            ..Route::default()
        },
        context,
        current: current.into(),
        segments: segments.to_vec(),
        search_params: &Document::new(),
    };
    let mut client_config = Value::Null;
    if is_allowed {
        client_config = configs.for_user(&page.context.req);
        filter_locales(&page.context.req, &mut client_config).await?;
    }
    let (template, _) = page.template().await?;
    let mut answer = page.answer(client_config, ui("NotFoundClient").into(), template);
    answer.not_found = true;
    answer.collection_icons = None;
    if !is_allowed {
        answer.visible_entities = VisibleEntities::default();
    }
    Ok(PageAnswer::View(Box::new(answer)))
}
