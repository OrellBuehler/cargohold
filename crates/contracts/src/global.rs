use serde::{Deserialize, Serialize};

use crate::{
    Access, AccessArgs, Authorship, BeforeOperationArgs, Component, DbName, Document,
    DocumentLocks, Drafts, Endpoint, Field, Function, GlobalAfterChangeArgs,
    GlobalBeforeValidateArgs, GlobalReadHookArgs, GlobalVersions, Hidden, Hook, IntoFunction,
    Label, LivePreview, OperationArgs, Select, SelectArgs, Toggle, Typescript, UrlArgs,
    collection::set_component, macros::model, toggle::toggles,
};

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Global(slug: String) {
        #[serde(skip_serializing_if = "GlobalAccess::is_empty")]
        access: GlobalAccess,
        admin: GlobalAdmin,
        authorship: Toggle<Authorship>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        db_name: Option<DbName>,
        endpoints: Toggle<Vec<Endpoint>>,
        fields: Vec<Field>,
        #[serde(rename = "generateFrontendURL")]
        frontend_url: async fn(UrlArgs) -> Option<String>,
        #[serde(rename = "graphQL")]
        graphql: Toggle<GraphqlGlobal>,
        #[serde(skip_serializing_if = "GlobalHooks::is_empty")]
        hooks: GlobalHooks,
        label: Option<Label>,
        llm_instructions: Option<String>,
        lock_documents: Toggle<DocumentLocks>,
        select: fn(SelectArgs) -> Option<Select>,
        typescript: Option<Typescript>,
        versions: Toggle<GlobalVersions>,
    }
}

impl Global {
    pub fn field(mut self, field: impl Into<Field>) -> Self {
        self.fields.push(field.into());
        self
    }

    pub fn endpoint(mut self, endpoint: Endpoint) -> Self {
        if let Toggle::Enabled(endpoints) = &mut self.endpoints {
            endpoints.push(endpoint);
        } else {
            self.endpoints = Toggle::Enabled(vec![endpoint]);
        }
        self
    }

    pub fn drafts(mut self, drafts: impl Into<Toggle<Drafts>>) -> Self {
        let versions = match self.versions {
            Toggle::Enabled(versions) => versions,
            Toggle::Unset | Toggle::Disabled => GlobalVersions::new(),
        };
        self.versions = versions.drafts(drafts).into();
        self
    }
}

macro_rules! global_access {
    ($($method:ident $field:ident)+) => {
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct GlobalAccess {
            $(#[serde(skip_serializing_if = "Option::is_none")]
            pub $field: Option<Function<AccessArgs, Access>>,)+
        }

        impl GlobalAccess {
            pub fn is_empty(&self) -> bool {
                $(self.$field.is_none())&&+
            }

            $(pub fn $field<M>(mut self, access: impl IntoFunction<AccessArgs, Access, M>) -> Self {
                self.$field = Some(access.into_function());
                self
            })+
        }

        impl Global {
            $(pub fn $method<M>(mut self, access: impl IntoFunction<AccessArgs, Access, M>) -> Self {
                self.access.$field = Some(access.into_function());
                self
            })+
        }
    };
}

global_access! {
    read_access read
    read_versions_access read_versions
    update_access update
    validate_access validate
}

macro_rules! global_hooks {
    ($($hook:ident($args:ty) -> $output:ty;)+) => {
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct GlobalHooks {
            $(#[serde(skip_serializing_if = "Vec::is_empty")]
            pub $hook: Vec<Hook<$args, $output>>,)+
        }

        impl GlobalHooks {
            pub fn is_empty(&self) -> bool {
                $(self.$hook.is_empty())&&+
            }
        }

        impl Global {
            $(pub fn $hook<M>(mut self, hook: impl IntoFunction<$args, $output, M>) -> Self {
                self.hooks.$hook.push(hook.into_function());
                self
            })+
        }
    };
}

global_hooks! {
    after_change(GlobalAfterChangeArgs) -> Option<Document>;
    after_read(GlobalReadHookArgs) -> Option<Document>;
    before_change(GlobalBeforeValidateArgs) -> Option<Document>;
    before_operation(BeforeOperationArgs) -> Option<OperationArgs>;
    before_read(GlobalReadHookArgs) -> Option<Document>;
    before_validate(GlobalBeforeValidateArgs) -> Option<Document>;
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct GlobalAdmin {
        #[serde(skip_serializing_if = "Document::is_empty")]
        components: Document,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        description: Option<Label>,
        group: Option<Label>,
        hidden: Option<Hidden>,
        live_preview: Option<LivePreview>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        meta: Document,
        preview: async fn(UrlArgs) -> Option<String>,
    }
}

impl GlobalAdmin {
    pub fn component(mut self, path: &str, component: impl Into<Component>) -> Self {
        set_component(&mut self.components, path, &component.into(), false);
        self
    }

    pub fn add_component(mut self, path: &str, component: impl Into<Component>) -> Self {
        set_component(&mut self.components, path, &component.into(), true);
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphqlGlobal {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disable_mutations: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disable_queries: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

toggles!(GraphqlGlobal);
