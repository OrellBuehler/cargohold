mod collections;
mod globals;
pub mod hierarchy;
mod latest;
mod restore;
mod save;
mod select;
mod status;

use cargohold_contracts::{Req, db::DbContext};

pub use collections::{Versions, check_file_access};
pub use globals::Globals;
pub use latest::{has_drafts, latest_version};
pub use save::{SaveVersion, save_version};
pub use status::{
    LocalizedStatus, StatusIntent, StatusRequest, available_locales, has_status_by_locale,
    published_in_locale, with_status_of,
};

fn db_context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

fn locale_of(req: &Req) -> Option<String> {
    req.locale.as_ref().map(|locale| locale.as_str().into())
}
