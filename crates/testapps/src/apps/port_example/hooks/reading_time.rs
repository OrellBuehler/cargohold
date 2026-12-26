use cargohold::{
    BeforeChangeArgs, Document,
    js::{Assign, Js, Prop, stringify},
};

pub fn reading_time(mut args: BeforeChangeArgs) -> Option<Document> {
    let words = Js::split(&stringify(args.data.prop("content").defined_or("")), " ").length();
    args.data
        .assign("readingTime", (words.to_number() / 200.0).ceil());
    Some(args.data)
}
