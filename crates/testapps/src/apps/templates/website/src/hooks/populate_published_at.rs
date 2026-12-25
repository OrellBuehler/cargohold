use cargohold::{
    BeforeChangeArgs, Document, Operation,
    js::{Assign, Js, Prop},
    now_iso,
};

pub fn populate_published_at(args: BeforeChangeArgs) -> Option<Document> {
    if args.operation == Operation::Create || args.operation == Operation::Update {
        if args.req.data.is_some() && !args.req.data.prop("publishedAt").is_truthy() {
            let now = now_iso();
            return Some(args.data.with("publishedAt", &now));
        }
    }
    Some(args.data)
}
