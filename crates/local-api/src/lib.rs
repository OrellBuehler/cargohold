use async_trait::async_trait;
use cargohold_contracts::{
    BulkResult, CancelJobs, Cms, CollectionPermissions, Count, CountGlobalVersions, CountVersions,
    Create, Delete, DeleteById, DistinctPage, Document, DocumentPermission, Duplicate, Error, Find,
    FindById, FindDistinct, FindGlobal, FindGlobalVersionById, FindGlobalVersions, FindVersionById,
    FindVersions, ForgotPassword, GlobalPermission, GlobalPermissions, HandleSchedules,
    HandledSchedules, HasFirstUser, Login, LoginResult, Page, Permission, Permissions, QueueJob,
    RenameFile, ResetPassword, RestoreGlobalVersion, RestoreVersion, Result, RunJobs,
    RunJobsResult, TotalDocs, Unlock, Update, UpdateById, UpdateGlobal, Validate, ValidateGlobal,
    ValidationResult, VerifyEmail,
};
use http::StatusCode;

fn known(exists: bool, entity: &str, slug: &str, operation: &str) -> Result<()> {
    if exists {
        return Ok(());
    }
    let separator = if operation.is_empty() { "" } else { " " };
    Err(Error::api(
        format!("The {entity} with slug {slug} can't be found.{separator}{operation}"),
        StatusCode::INTERNAL_SERVER_ERROR,
    ))
}

macro_rules! check {
    ($cms:ident $args:ident collection $operation:literal) => {
        known(
            $cms.config.collection(&$args.collection).is_some(),
            "collection",
            &$args.collection,
            $operation,
        )?
    };
    ($cms:ident $args:ident global $operation:literal) => {
        known(
            $cms.config.global(&$args.slug).is_some(),
            "global",
            &$args.slug,
            $operation,
        )?
    };
    ($cms:ident $args:ident versions $operation:literal) => {
        known(
            $cms.config.global(&$args.global).is_some(),
            "global",
            &$args.global,
            $operation,
        )?
    };
    ($cms:ident $args:ident any $operation:literal) => {};
}

macro_rules! local_api {
    ($($group:ident {
        $($method:ident($args:ty) -> $output:ty: $entity:ident $operation:literal;)+
    })+) => {
        #[async_trait]
        pub trait LocalApi {
            $($(async fn $method(&self, args: $args) -> Result<$output>;)+)+
        }

        #[async_trait]
        impl LocalApi for Cms {
            $($(async fn $method(&self, mut args: $args) -> Result<$output> {
                check!(self args $entity $operation);
                let req = self.request(std::mem::take(&mut args.request));
                self.operations.$group.$method(req, args).await
            })+)+
        }
    };
}

local_api! {
    read {
        find(Find) -> Page: collection "Find Operation.";
        find_by_id(FindById) -> Option<Document>: collection "Find By ID Operation.";
        find_distinct(FindDistinct) -> DistinctPage: collection "Find Operation.";
        count(Count) -> TotalDocs: collection "Count Operation.";
    }
    write {
        create(Create) -> Document: collection "Create Operation.";
        duplicate(Duplicate) -> Document: collection "Duplicate Operation.";
        update(Update) -> BulkResult: collection "Update Operation.";
        update_by_id(UpdateById) -> Document: collection "Update Operation.";
        delete(Delete) -> BulkResult: collection "Delete Operation.";
        delete_by_id(DeleteById) -> Document: collection "Delete Operation.";
        validate(Validate) -> ValidationResult: collection "Validate Operation.";
        rename_file(RenameFile) -> Document: collection "";
    }
    versions {
        find_versions(FindVersions) -> Page: collection "Find Versions Operation.";
        find_version_by_id(FindVersionById) -> Option<Document>:
            collection "Find Version By ID Operation.";
        count_versions(CountVersions) -> TotalDocs: collection "Count Versions Operation.";
        restore_version(RestoreVersion) -> Document: collection "Restore Version Operation.";
    }
    globals {
        find_global(FindGlobal) -> Option<Document>: global "";
        update_global(UpdateGlobal) -> Document: global "";
        validate_global(ValidateGlobal) -> ValidationResult: global "Validate Operation.";
        find_global_versions(FindGlobalVersions) -> Page: global "";
        find_global_version_by_id(FindGlobalVersionById) -> Option<Document>: global "";
        count_global_versions(CountGlobalVersions) -> TotalDocs:
            versions "Count Global Versions Operation.";
        restore_global_version(RestoreGlobalVersion) -> Document: global "";
    }
    auth {
        login(Login) -> LoginResult: collection "Login Operation.";
        has_first_user(HasFirstUser) -> bool: collection "";
        forgot_password(ForgotPassword) -> Option<String>:
            collection "Forgot Password Operation.";
        reset_password(ResetPassword) -> LoginResult: collection "Reset Password Operation.";
        unlock(Unlock) -> bool: collection "Unlock Operation.";
        verify_email(VerifyEmail) -> bool: collection "Verify Email Operation.";
        permissions(Permission) -> Permissions: any "";
        document_permissions(DocumentPermission) -> CollectionPermissions: collection "";
        global_permissions(GlobalPermission) -> GlobalPermissions: global "";
    }
    jobs {
        queue(QueueJob) -> Document: any "";
        run(RunJobs) -> RunJobsResult: any "";
        cancel(CancelJobs) -> (): any "";
        handle_schedules(HandleSchedules) -> HandledSchedules: any "";
    }
}
