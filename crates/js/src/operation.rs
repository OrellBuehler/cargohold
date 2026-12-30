use std::{mem::take, sync::Arc};

use cargohold_contracts::{
    BeforeOperationArgs, Document, File, Id, OperationArgs, OperationResult, Result, User, Value,
    json,
};

use crate::{Assign, Js, Prop};

pub trait OperationParts {
    fn arg(&self, name: &str) -> Option<Value>;

    fn set_arg(&mut self, name: &str, value: impl Js) -> Result<()>;

    fn set_arg_at(&mut self, path: &[&str], value: impl Js) -> Result<()>;

    fn data_ref(&self) -> Option<&Document>;

    fn data_mut(&mut self) -> Option<&mut Document>;

    fn id_ref(&self) -> Option<&Id>;

    fn with_data_of(self, data: Document) -> Self;

    fn with_arg(self, name: &str, value: impl Js) -> Result<Self>
    where
        Self: Sized;
}

macro_rules! data {
    ($args:expr, $part:ident, $($own:tt)+) => {
        match $args {
            OperationArgs::Create(args) => Some($($own)+ args.data),
            OperationArgs::Duplicate(args) => Some($($own)+ args.data),
            OperationArgs::ForgotPassword(args) => Some($($own)+ args.data),
            OperationArgs::Login(args) => Some($($own)+ args.data),
            OperationArgs::RegisterFirstUser(args) => Some($($own)+ args.data),
            OperationArgs::ResetPassword(args) => Some($($own)+ args.data),
            OperationArgs::Unlock(args) => Some($($own)+ args.data),
            OperationArgs::Update(args) => Some($($own)+ args.data),
            OperationArgs::UpdateById(args) => Some($($own)+ args.data),
            OperationArgs::UpdateGlobal(args) => Some($($own)+ args.data),
            OperationArgs::FindById(args) => args.data.$part(),
            OperationArgs::FindGlobal(args) => args.data.$part(),
            OperationArgs::Validate(args) => args.data.$part(),
            OperationArgs::ValidateGlobal(args) => args.data.$part(),
            _ => None,
        }
    };
}

macro_rules! each {
    ($args:expr, $own:ident => $code:expr) => {
        each! { $args, $own => $code,
            Find FindById FindDistinct Count Create Duplicate Update UpdateById Delete DeleteById
            Validate RenameFile FindVersions FindVersionById CountVersions RestoreVersion FindGlobal
            UpdateGlobal ValidateGlobal FindGlobalVersions FindGlobalVersionById CountGlobalVersions
            RestoreGlobalVersion Login Logout Me Refresh RegisterFirstUser ForgotPassword
            ResetPassword Unlock VerifyEmail HasFirstUser Permission DocumentPermission
            GlobalPermission QueueJob RunJobs CancelJobs HandleSchedules
        }
    };
    ($args:expr, $own:ident => $code:expr, $($name:ident)+) => {
        match $args {
            $(OperationArgs::$name($own) => $code,)+
        }
    };
}

macro_rules! filter {
    ($args:expr, $part:ident, $($own:tt)+) => {
        match $args {
            OperationArgs::CancelJobs(args) => Some($($own)+ args.filter),
            OperationArgs::Count(args) => Some($($own)+ args.filter),
            OperationArgs::CountGlobalVersions(args) => Some($($own)+ args.filter),
            OperationArgs::CountVersions(args) => Some($($own)+ args.filter),
            OperationArgs::Find(args) => Some($($own)+ args.filter),
            OperationArgs::FindDistinct(args) => Some($($own)+ args.filter),
            OperationArgs::FindGlobalVersions(args) => Some($($own)+ args.filter),
            OperationArgs::FindVersions(args) => Some($($own)+ args.filter),
            OperationArgs::RunJobs(args) => Some($($own)+ args.filter),
            OperationArgs::Delete(args) => args.filter.$part(),
            OperationArgs::Update(args) => args.filter.$part(),
            _ => None,
        }
    };
}

fn file_of(args: &mut OperationArgs) -> Option<&mut Option<File>> {
    match args {
        OperationArgs::Create(args) => Some(&mut args.file),
        OperationArgs::Update(args) => Some(&mut args.file),
        OperationArgs::UpdateById(args) => Some(&mut args.file),
        _ => None,
    }
}

impl OperationParts for OperationArgs {
    fn arg(&self, name: &str) -> Option<Value> {
        if name == "where" {
            let filter = filter!(self, as_ref, &)?;
            return (!filter.is_empty()).then(|| filter.clone().into());
        }
        if let (Self::Duplicate(args), "duplicateFromID") = (self, name) {
            return Some(json!(args.id));
        }
        let args = each!(self, args => serde_json::to_value(args)).ok()?;
        args.prop(name).cloned()
    }

    fn set_arg(&mut self, name: &str, value: impl Js) -> Result<()> {
        let value = value.to_json();
        if name == "where"
            && let Some(filter) = filter!(self, as_mut, &mut)
        {
            *filter = value.unwrap_or_default().into();
            return Ok(());
        }
        let data = self.data_mut().map(take);
        let file = file_of(self).and_then(Option::take);
        each!(&mut *self, args => {
            let request = take(&mut args.request);
            let mut parts = serde_json::to_value(&*args)?;
            parts.assign(name, value);
            **args = serde_json::from_value(parts)?;
            args.request = request;
        });
        if let (Some(own), Some(data)) = (self.data_mut(), data) {
            *own = data;
        }
        if let Some(own) = file_of(self) {
            *own = file;
        }
        Ok(())
    }

    fn set_arg_at(&mut self, path: &[&str], value: impl Js) -> Result<()> {
        let [name, path @ ..] = path else {
            return Ok(());
        };
        let mut own = self.arg(name).unwrap_or_else(|| json!({}));
        own.assign_at(path, value);
        self.set_arg(name, own)
    }

    fn data_ref(&self) -> Option<&Document> {
        data!(self, as_ref, &)
    }

    fn data_mut(&mut self) -> Option<&mut Document> {
        data!(self, as_mut, &mut)
    }

    fn id_ref(&self) -> Option<&Id> {
        match self {
            Self::DeleteById(args) => Some(&args.id),
            Self::FindById(args) => Some(&args.id),
            Self::FindVersionById(args) => Some(&args.id),
            Self::RenameFile(args) => Some(&args.id),
            Self::RestoreVersion(args) => Some(&args.id),
            Self::UpdateById(args) => Some(&args.id),
            Self::Validate(args) => args.id.as_ref(),
            _ => None,
        }
    }

    fn with_data_of(mut self, data: Document) -> Self {
        if let Some(own) = self.data_mut() {
            *own = data;
        }
        self
    }

    fn with_arg(mut self, name: &str, value: impl Js) -> Result<Self> {
        self.set_arg(name, value)?;
        Ok(self)
    }
}

pub trait ResultParts {
    fn doc_ref(&self) -> Option<&Document>;

    fn doc_mut(&mut self) -> Option<&mut Document>;

    fn docs_mut(&mut self) -> &mut [Document];

    fn docs_ref(&self) -> &[Document];

    fn has_docs(&self) -> bool;

    fn token_ref(&self) -> Option<&String>;

    fn total_docs(&self) -> Option<i64>;

    fn user_ref(&self) -> Option<&User>;

    fn with_doc(self, doc: Document) -> Self;

    fn with_docs(self, docs: Vec<Document>) -> Self;
}

impl ResultParts for OperationResult {
    fn doc_ref(&self) -> Option<&Document> {
        match self {
            Self::Document(doc) => Some(doc),
            _ => None,
        }
    }

    fn doc_mut(&mut self) -> Option<&mut Document> {
        match self {
            Self::Document(doc) => Some(doc),
            _ => None,
        }
    }

    fn docs_mut(&mut self) -> &mut [Document] {
        match self {
            Self::Bulk(result) => &mut result.docs,
            Self::Page(page) => &mut page.docs,
            _ => &mut [],
        }
    }

    fn has_docs(&self) -> bool {
        matches!(self, Self::Bulk(_) | Self::Page(_))
    }

    fn docs_ref(&self) -> &[Document] {
        match self {
            Self::Bulk(result) => &result.docs,
            Self::Page(page) => &page.docs,
            _ => &[],
        }
    }

    fn token_ref(&self) -> Option<&String> {
        match self {
            Self::Login(login) => login.token.as_ref(),
            Self::Token(token) => token.as_ref(),
            _ => None,
        }
    }

    fn total_docs(&self) -> Option<i64> {
        match self {
            Self::DistinctPage(page) => Some(page.info.total_docs),
            Self::Page(page) => Some(page.info.total_docs),
            Self::TotalDocs(count) => Some(count.total_docs),
            _ => None,
        }
    }

    fn user_ref(&self) -> Option<&User> {
        match self {
            Self::Login(login) => login.user.as_ref(),
            Self::Refresh(refresh) => Some(&refresh.user),
            _ => None,
        }
    }

    fn with_doc(mut self, doc: Document) -> Self {
        if let Self::Document(own) = &mut self {
            *own = doc;
        }
        self
    }

    fn with_docs(mut self, docs: Vec<Document>) -> Self {
        match &mut self {
            Self::Bulk(result) => result.docs = docs,
            Self::Page(page) => page.docs = docs,
            _ => {}
        }
        self
    }
}

pub trait ChangeFile {
    fn change_file(&mut self, change: impl FnOnce(&mut File));

    fn set_file(&mut self, file: File);
}

impl ChangeFile for BeforeOperationArgs {
    fn change_file(&mut self, change: impl FnOnce(&mut File)) {
        if let Some(mut file) = self.req.file.as_deref().cloned() {
            change(&mut file);
            self.set_file(file);
        }
    }

    fn set_file(&mut self, file: File) {
        let own = match &mut self.args {
            OperationArgs::Create(args) => &mut args.file,
            OperationArgs::Update(args) => &mut args.file,
            OperationArgs::UpdateById(args) => &mut args.file,
            _ => return,
        };
        *own = Some(file.clone());
        self.req = self.req.with(|parts| parts.file = Some(Arc::new(file)));
    }
}
