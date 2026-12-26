use cargohold::{AccessArgs, AdminAccessArgs};

pub fn authenticated(args: AccessArgs) -> bool {
    args.req.user.is_some()
}

pub fn users_admin_access(args: AdminAccessArgs) -> bool {
    args.req.user.is_some()
}
