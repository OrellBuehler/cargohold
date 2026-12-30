use oxc::ast::ast::{CallExpression, Expression, ObjectExpression};

use super::{
    Kind, Nothing, Result, Term, Translator,
    callbacks::only_expressions,
    members::{AFTER_SCHEDULE, BEFORE_SCHEDULE, DECISION, QUEUEABLE},
    stop,
    values::{Property, bare},
};
use crate::rust::snake;

const ROOT: &str = "args";

impl<'a> Translator<'_, 'a> {
    pub fn schedule_call(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        if self.package_function(&call.callee).as_deref()
            == Some("countRunnableOrActiveJobsForQueue")
        {
            return self.jobs_of_queue(call).map(Some);
        }
        if self.root != ROOT {
            return Ok(None);
        }
        let Ok(function) = self.try_out(|own| own.value(&call.callee)) else {
            return Ok(None);
        };
        let kind = match (function.kind, &*function.code) {
            (Kind::Scheduler, "args.default_before_schedule") => Kind::Fields(DECISION),
            (Kind::Scheduler, "args.default_after_schedule") => Kind::Undefined,
            _ => return Ok(None),
        };
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let [given] = arguments.as_slice() else {
            return stop("calls the default of a schedule in an unusual way");
        };
        if !self.is_whole_schedule(given)? {
            return stop("calls the default of a schedule with other arguments");
        }
        let code = format!("{}.clone().call({ROOT}.clone())", function.code);
        self.wait(&code, kind).map(Some)
    }

    fn is_whole_schedule(&mut self, given: &Expression<'a>) -> Result<bool> {
        let Expression::ObjectExpression(object) = given.get_inner_expression() else {
            let term = self.value(given)?;
            let is_own = matches!(term.kind, Kind::Fields(AFTER_SCHEDULE | BEFORE_SCHEDULE));
            return Ok(is_own && term.code == ROOT);
        };
        for property in self.properties(object)? {
            let is_own = match property {
                Property::Value(key, value) => {
                    let term = self.value(value)?;
                    bare(&term.code) == format!("{ROOT}.{}", snake(&key))
                        || matches!(key.as_str(), "error" | "job" | "status")
                            && term.code == format!("{ROOT}.outcome.schedule_{key}()")
                }
                Property::Spread(value) => {
                    let term = self.value(value)?;
                    term.code == ROOT
                }
                Property::Computed(..) => false,
            };
            if !is_own {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn jobs_of_queue(&mut self, call: &CallExpression<'a>) -> Result<Term> {
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let [options] = arguments.as_slice() else {
            return stop("counts the jobs of a queue in an unusual way");
        };
        let Expression::ObjectExpression(options) = options.get_inner_expression() else {
            return stop("counts the jobs of a queue in an unusual way");
        };
        let mut req = None;
        let mut parts = Vec::new();
        for property in self.properties(options)? {
            let Property::Value(key, value) = property else {
                return stop("counts the jobs of a queue in an unusual way");
            };
            let value = match key.as_str() {
                "req" => {
                    let term = self.value(value)?;
                    if term.kind != Kind::Request {
                        return stop("counts the jobs of a queue in an unusual way");
                    }
                    req = Some(self.lent_request(&term.code));
                    continue;
                }
                "onlyScheduled" => self.condition(value)?.into_code(),
                "queue" => {
                    let term = self.value(value)?;
                    self.text(&term)?
                }
                "taskSlug" | "workflowSlug" => {
                    let term = self.value(value)?;
                    if term.is_nothing() {
                        continue;
                    }
                    format!("{}.string()", self.reference(&term)?)
                }
                _ => return stop(format!("counts the jobs of a queue by `{key}`")),
            };
            parts.push(format!("{}: {value}", snake(&key)));
        }
        let Some(req) = req else {
            return stop("counts the jobs of a queue without a request");
        };
        if parts.len() < 4 {
            parts.push("..RunnableJobs::default()".into());
        }
        let code = format!(
            "count_runnable_or_active_jobs({req}, RunnableJobs {{ {} }})",
            parts.join(", ")
        );
        self.wait(&code, Kind::Integer)
    }

    pub fn decision(&mut self, object: &ObjectExpression<'a>) -> Result<String> {
        let mut parts = Vec::new();
        let mut rest = String::from("..ScheduleDecision::default()");
        for property in self.properties(object)? {
            let (key, value) = match property {
                Property::Value(key, value) => (key, value),
                Property::Spread(value) if parts.is_empty() => {
                    let term = self.value(value)?;
                    if term.kind != Kind::Fields(DECISION) {
                        return stop("spreads something else into the plan of a job");
                    }
                    rest = format!("..{}", term.code);
                    continue;
                }
                _ => return stop("decides about a job in an unusual way"),
            };
            let name = snake(&key);
            let value = match key.as_str() {
                "shouldSchedule" => self.condition(value)?.into_code(),
                "input" => {
                    let term = self.value(value)?;
                    match term.is_nothing() {
                        true => "None".into(),
                        false => format!("Some({})", self.document(&term)?),
                    }
                }
                "waitUntil" => self.wait_until(value)?,
                _ => return stop(format!("sets `{key}` of the plan of a job")),
            };
            parts.push(format!("{name}: {value}"));
        }
        if parts.len() < DECISION.len() {
            parts.push(rest);
        }
        Ok(format!("ScheduleDecision {{ {} }}", parts.join(", ")))
    }

    fn wait_until(&mut self, value: &Expression<'a>) -> Result<String> {
        if let Some(date) = self.optional_date(value)? {
            return Ok(date);
        }
        let term = self.value(value)?;
        let given = term.code.strip_prefix("date_of(&");
        let given = given.and_then(|own| own.strip_suffix(')'));
        Ok(match (given, term.kind) {
            _ if term.is_nothing() => "None".into(),
            (Some(given), _) => format!("{given}.clone()"),
            (_, Kind::Date) => format!("Some({})", self.iso_text(&term)?),
            (_, Kind::MaybeDate(_)) => format!("{}.and_then(iso_date)", term.code),
            _ => return stop("waits for something else than a date"),
        })
    }

    pub fn schedule_date(&self, object: &Term, key: &str) -> Option<Term> {
        let is_own = matches!(object.kind, Kind::Fields(DECISION | QUEUEABLE));
        let code = format!("date_of(&{}.wait_until)", object.code);
        (is_own && key == "waitUntil").then(|| Term::new(code, Kind::MaybeDate(Nothing::Undefined)))
    }
}
