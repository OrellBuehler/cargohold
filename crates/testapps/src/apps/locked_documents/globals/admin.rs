use cargohold::{DocumentLocks, Global, text};

pub fn admin_global() -> Global {
    Global::new("admin")
        .lock_documents(DocumentLocks { duration: 10 })
        .field(text("adminText"))
        .versions(false)
}
