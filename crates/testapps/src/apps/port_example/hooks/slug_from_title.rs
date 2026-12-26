use cargohold::{
    FieldHookArgs, Value,
    js::{Js, Prop, pattern},
};

fn format(text: Option<&Value>) -> Option<Value> {
    text.lower_case()
        .trimmed()
        .replaced(pattern!(r"\s+", "g"), "-")
        .replaced(pattern!(r"[^\w-]+", "g"), "")
        .to_json()
}

pub fn slug_from_title(args: FieldHookArgs) -> Option<Value> {
    if args.value.type_of() == "string" && args.value.length().to_number() > 0.0 {
        return format(args.value.as_ref());
    }
    if args.data.prop("title").is_truthy() {
        format(args.data.prop("title"))
    } else {
        args.value
    }
}
