use cargohold::{
    BeforeChangeArgs, Document, Operation,
    js::{Assign, Prop, random_hex, sha256_hex},
};

pub fn add_token(mut args: BeforeChangeArgs) -> Option<Document> {
    if args.operation == Operation::Create {
        if args.req.user.is_some() {
            args.data.assign("createdBy", args.req.user.prop("id"));
        }
        let token = random_hex(32);
        args.data.assign("token", sha256_hex(&token));
    }
    Some(args.data)
}
