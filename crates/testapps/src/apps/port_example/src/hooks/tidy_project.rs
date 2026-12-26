use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Assign, Js, Prop, Set, objects_mut, recode, without},
    json,
};

pub fn tidy_project(args: BeforeChangeArgs) -> Option<Document> {
    let mut project = without(&args.data, &["draftNotes"]);
    let value = project
        .prop("labels")
        .list()
        .map(|items| {
            items
                .iter()
                .map(|label| label.trimmed().lower_case().to_json())
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .zip(0i64..)
                .filter(|&(label, index)| items.index_of(label).is(index))
                .map(|(label, _)| label)
                .cloned()
                .collect::<Value>()
        });
    project.assign("labels", value);
    let mut seen = Set::default();
    let value = project
        .prop("links")
        .truthy_or(json!([]))
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|link| {
                    if seen.contains(link.prop("url")) {
                        return false;
                    }
                    seen.add(link.prop("url"));
                    true
                })
                .cloned()
                .collect::<Value>()
        });
    project.assign("links", value);
    let mut items = project.prop("steps").cloned();
    for (step, index) in objects_mut(&mut items).zip(0i64..) {
        step.assign("position", (index as f64) + 1.0);
        let value =
            step.prop("hours").to_number() * project.prop("rate").truthy_or(100).to_number();
        step.assign("cost", value);
    }
    project.assign("steps", items);
    let mut items_2 = project.prop("links").cloned();
    for link in objects_mut(&mut items_2) {
        link.assign("checked", true);
    }
    project.assign("links", items_2);
    let value = project
        .prop("steps")
        .truthy_or(json!([]))
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    Some(Value::from(format!(
                        "{} ({})",
                        item.prop("title").to_text(),
                        item.prop("hours").to_text()
                    )))
                })
                .collect::<Value>()
        })
        .join(", ");
    project.assign("summary", value);
    let value = project.prop("steps").at(-1).prop("title").cloned();
    project.assign("lastStep", value);
    let value = project
        .prop("steps")
        .truthy_or(json!([]))
        .list()
        .and_then(|items| {
            items
                .iter()
                .position(|step_2| step_2.prop("isMain").is_truthy())
        })
        .map_or(-1, |at| at as i64);
    project.assign("mainStep", value);
    let value = recode(project.prop("title").to_text(), "utf8", "base64url");
    project.assign("code", value);
    Some(project)
}
