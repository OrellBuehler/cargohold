use cargohold::{
    FieldHookArgs, Value,
    js::{Js, Prop, pattern},
};

pub fn slug_from_title(args: FieldHookArgs) -> Option<Value> {
    if args.value.type_of() == "string" && args.value.length().to_number() > 0.0 {
        return args
            .value
            .lower_case()
            .trimmed()
            .replaced(pattern!(r"\s+", "g"), "-")
            .replaced(pattern!(r"[^\w-]+", "g"), "")
            .to_json();
    }
    if args.data.prop("title").is_truthy() {
        args.data
            .prop("title")
            .lower_case()
            .trimmed()
            .replaced(pattern!(r"\s+", "g"), "-")
            .replaced(pattern!(r"[^\w-]+", "g"), "")
            .to_json()
    } else {
        args.value
    }
}
