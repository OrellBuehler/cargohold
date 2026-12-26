mod account;
mod build_form_state;
mod client_config;
mod columns;
mod component;
mod component_data;
mod context;
mod copy_locale;
mod dashboard;
mod date;
mod document;
mod entity;
mod files;
mod form_data;
mod form_state;
mod hierarchy_tab;
mod join;
mod layout;
mod list;
mod locking;
mod meta;
mod nav;
mod page;
mod preferences;
mod preview;
mod render_field;
mod route;
mod schedule;
mod schema;
mod slug;
mod switch_language;
mod table;
mod table_state;
mod thumbnail;
mod url;
mod version_status;

use async_trait::async_trait;
use cargohold_contracts::{
    Document, Error, File, Layout, PageAnswer, PageArgs, Panel, Req, Result, ServerFunction, Value,
    json,
};

pub use crate::files::PanelFiles;
use crate::{
    client_config::ClientConfigs,
    context::{Context, called_locale, chosen_locale},
};

#[derive(Default)]
pub struct AdminPanel {
    configs: ClientConfigs,
    files: PanelFiles,
}

impl AdminPanel {
    pub fn new(files: PanelFiles) -> Self {
        Self {
            configs: ClientConfigs::default(),
            files,
        }
    }
}

#[async_trait]
impl Panel for AdminPanel {
    fn file(&self, path: &str) -> Option<File> {
        self.files.get(path)
    }

    async fn layout(&self, req: Req) -> Result<Layout> {
        let locale = chosen_locale(&req, &Document::new()).await?;
        layout::layout(&self.configs, Context::new(req, locale).await?).await
    }

    async fn page(&self, req: Req, args: PageArgs) -> Result<PageAnswer> {
        page::page(&self.configs, req, args).await
    }

    async fn call(&self, req: Req, call: ServerFunction) -> Result<Value> {
        let locale = called_locale(&req).await?;
        let context = Context::new(req, locale).await?;
        let req = context.req.clone();
        if req.user.is_some() && !context.permissions.can_access_admin {
            return Err(Error::unauthorized(&req.i18n));
        }
        let call = match call {
            ServerFunction::FormState(args) => {
                return build_form_state::call(req, *args).await;
            }
            ServerFunction::SwitchLanguage { lang } => return switch_language::switch(&req, &lang),
            call if req.user.is_some() => call,
            _ => return Err(Error::unauthorized(&req.i18n)),
        };
        match call {
            ServerFunction::GetActivityWidgetDocs(args) => {
                Ok(json!(dashboard::activity::docs(&req, args).await?))
            }
            ServerFunction::GetDefaultLayout(_) => {
                Ok(json!(dashboard::default_layout(&context).await?))
            }
            ServerFunction::RenderWidget(args) => {
                Ok(json!(dashboard::render_widget(&context, args).await))
            }
            ServerFunction::RenderList(args) => {
                Ok(json!(list::render_list(&context, *args).await?))
            }
            ServerFunction::TableState(args) => Ok(table_state::call(&context, *args).await),
            ServerFunction::RenderDocument(args) => {
                document::render_document(&context, *args).await
            }
            ServerFunction::RenderDocumentSlots(args) => {
                document::render_slots(&context, args).await
            }
            ServerFunction::CopyDataFromLocale(args) => copy_locale::copy(&req, args).await,
            ServerFunction::GetUpcomingScheduledPublish(args) => {
                schedule::upcoming(&req, args).await
            }
            ServerFunction::SchedulePublish(args) => schedule::change(&req, args).await,
            ServerFunction::RenderField(args) => render_field::render(&req, *args).await,
            ServerFunction::RenderTab(args) => Ok(json!(nav::render_tab(&context, &args).await)),
            ServerFunction::Slugify(args) => slug::slugify(&req, *args).await,
            ServerFunction::FormState(_) | ServerFunction::SwitchLanguage { .. } => {
                unreachable!("answered above")
            }
        }
    }
}
