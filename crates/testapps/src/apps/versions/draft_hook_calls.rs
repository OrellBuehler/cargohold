use cargohold::{Req, Value, json};

pub fn record_draft_hook(req: &Req, draft: bool, stage: &str) {
    if let Some(Value::Array(mut calls)) = req.context.get("draftHookCalls") {
        calls.push(json!({ "draft": draft, "stage": stage }));
        req.context.set("draftHookCalls", calls);
    }
}
