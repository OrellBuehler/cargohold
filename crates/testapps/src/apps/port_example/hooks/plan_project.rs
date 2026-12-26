use cargohold::{
    BeforeValidateArgs, Document, Find, LocalApi, Operation, Result,
    js::{
        Assign, Js, Prop, add, get_date, get_full_year, get_month, iso_date, local_time, now_ms,
        set_date, set_hours, time_of, valid_iso_date,
    },
    json,
};

pub async fn plan_project(mut args: BeforeValidateArgs) -> Result<Option<Document>> {
    if args.operation == Operation::Create {
        let last = args
            .req
            .cms
            .find(
                Find::new("projects")
                    .depth(0)
                    .limit(1)
                    .req(&args.req)
                    .sort("-number"),
            )
            .await?;
        let year = get_full_year(now_ms());
        args.data.assign(
            "number",
            add(last.docs.first().prop("number").defined_or(0), 1),
        );
        let value = format!(
            "{}-{}",
            year.to_text(),
            args.data
                .prop("number")
                .to_text()
                .pad_start(4, "0")
                .to_text()
        );
        args.data.assign("reference", value);
    }
    let start = time_of(args.data.prop("start"));
    let mut due = start;
    due = set_date(due, [get_date(due) + 14.0]);
    due = set_hours(due, [17.0, 0.0, 0.0, 0.0]);
    args.data.assign("due", valid_iso_date(due)?);
    let mut next = local_time([get_full_year(start), get_month(start), 1.0]);
    while next < due {
        next = time_of(next + ((((7.0 * 24.0) * 60.0) * 60.0) * 1000.0));
    }
    args.data.assign("review", iso_date(next));
    args.data.assign("counts", json!({ "views": 0 }));
    let value = add(args.data.prop("counts").prop("views"), 1);
    args.data.assign_at(&["counts", "views"], value);
    Ok(Some(args.data))
}
