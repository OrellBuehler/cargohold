use cargohold::{
    BeforeChangeArgs, Document, Operation,
    js::{Assign, Js, Prop, iso_date, now_ms},
};

pub fn populate_published_at(args: BeforeChangeArgs) -> Option<Document> {
    if args.operation == Operation::Create || args.operation == Operation::Update {
        if args.req.data.is_some() && !args.req.data.prop("publishedAt").is_truthy() {
            let now = now_ms();
            return Some(args.data.with("publishedAt", iso_date(now)));
        }
    }
    Some(args.data)
}
