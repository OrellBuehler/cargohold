use cargohold_contracts::{Result, Value, js_number, json};
use cargohold_js::{Js, Prop, Slug, date_fns::*, escaped_html, lodash, stringify};

const CASES: &str = include_str!("packages.jsonl");

fn number(value: Option<&Value>) -> f64 {
    match value.is_nullish() {
        true => f64::NAN,
        false => value.to_number(),
    }
}

macro_rules! numbers {
    ($name:expr, $args:expr; $($one:literal $of_one:ident)+; $($two:literal $of_two:ident)+) => {
        match $name {
            $($one => Some($of_one(number($args.prop(0))).into()),)+
            $($two => Some($of_two(number($args.prop(0)), number($args.prop(1))).into()),)+
            _ => None,
        }
    };
}

struct Answer(Value);

impl From<f64> for Answer {
    fn from(number: f64) -> Self {
        Self(js_number(number))
    }
}

impl From<bool> for Answer {
    fn from(is_so: bool) -> Self {
        Self(is_so.into())
    }
}

fn of_dates(name: &str, args: &Value) -> Option<Answer> {
    numbers! { name, args;
        "startOfMinute" start_of_minute
        "endOfMinute" end_of_minute
        "startOfHour" start_of_hour
        "endOfHour" end_of_hour
        "startOfDay" start_of_day
        "endOfDay" end_of_day
        "startOfMonth" start_of_month
        "endOfMonth" end_of_month
        "startOfQuarter" start_of_quarter
        "endOfQuarter" end_of_quarter
        "startOfYear" start_of_year
        "endOfYear" end_of_year
        "isWeekend" is_weekend
        "getISOWeek" get_iso_week
        "getWeek" get_week
        "getQuarter" get_quarter
        "getDayOfYear" get_day_of_year
        "getDaysInMonth" get_days_in_month
        "getUnixTime" get_unix_time
        "fromUnixTime" from_unix_time;
        "addMilliseconds" add_milliseconds
        "subMilliseconds" sub_milliseconds
        "addSeconds" add_seconds
        "subSeconds" sub_seconds
        "addMinutes" add_minutes
        "subMinutes" sub_minutes
        "addHours" add_hours
        "subHours" sub_hours
        "addDays" add_days
        "subDays" sub_days
        "addBusinessDays" add_business_days
        "subBusinessDays" sub_business_days
        "addWeeks" add_weeks
        "subWeeks" sub_weeks
        "addMonths" add_months
        "subMonths" sub_months
        "addQuarters" add_quarters
        "subQuarters" sub_quarters
        "addYears" add_years
        "subYears" sub_years
        "differenceInMilliseconds" difference_in_milliseconds
        "differenceInSeconds" difference_in_seconds
        "differenceInMinutes" difference_in_minutes
        "differenceInHours" difference_in_hours
        "differenceInCalendarDays" difference_in_calendar_days
        "differenceInDays" difference_in_days
        "differenceInWeeks" difference_in_weeks
        "differenceInCalendarMonths" difference_in_calendar_months
        "differenceInMonths" difference_in_months
        "differenceInCalendarYears" difference_in_calendar_years
        "differenceInYears" difference_in_years
        "compareAsc" compare_asc
        "compareDesc" compare_desc
        "startOfWeek" start_of_week
        "endOfWeek" end_of_week
        "isSameDay" is_same_day
        "isSameMonth" is_same_month
        "isSameYear" is_same_year
        "setMonth" set_month
    }
}

fn texts(list: Option<&Value>) -> Vec<&str> {
    let items = list.and_then(Value::as_array).into_iter().flatten();
    items.filter_map(Value::as_str).collect()
}

fn answer(name: &str, args: &Value) -> Result<Option<Value>> {
    if let Some(Answer(answer)) = of_dates(name, args) {
        return Ok(Some(answer));
    }
    let [first, second, third] = [args.prop(0), args.prop(1), args.prop(2)];
    let dates = [first, second, third].map(number);
    let path = second.to_text();
    let answer = match name {
        "add" | "sub" => {
            let part = |name: &str| second.prop(name).to_number();
            let duration = Duration {
                years: part("years"),
                months: part("months"),
                weeks: part("weeks"),
                days: part("days"),
                hours: part("hours"),
                minutes: part("minutes"),
                seconds: part("seconds"),
            };
            let run = if name == "add" { add } else { sub };
            js_number(run(dates[0], duration))
        }
        "isWithinInterval" => is_within_interval(dates[0], dates[1], dates[2]).into(),
        "max" => js_number(latest(dates)),
        "min" => js_number(earliest(dates)),
        "format" => format(dates[0], &path)?.into(),
        "formatIn" => format_in(dates[0], second, third)?.into(),
        "formatISO" => format_iso(dates[0])?.into(),
        "parseISO" => js_number(parse_iso(first)),
        "camelCase" => lodash::camel_case(first).into(),
        "capitalize" => lodash::capitalize(first).into(),
        "deburr" => lodash::deburr(first).into(),
        "kebabCase" => lodash::kebab_case(first).into(),
        "lowerFirst" => lodash::lower_first(first).into(),
        "snakeCase" => lodash::snake_case(first).into(),
        "startCase" => lodash::start_case(first).into(),
        "truncate" => lodash::truncate(first, second, third).into(),
        "upperFirst" => lodash::upper_first(first).into(),
        "words" => lodash::words(first),
        "get" => return Ok(lodash::get(first, second).cloned()),
        "isEqual" => lodash::is_equal(first, second).into(),
        "isEmpty" => lodash::is_empty(first).into(),
        "pick" => lodash::pick(first, &texts(second)).into(),
        "compact" => lodash::compact(first),
        "uniq" => lodash::uniq(first),
        "chunk" => lodash::chunk(first, second),
        "groupBy" => lodash::group_by(first, &path).into(),
        "keyBy" => lodash::key_by(first, &path).into(),
        "sumBy" => return Ok(lodash::sum_by(first, &path)),
        "uniqBy" => lodash::uniq_by(first, &path),
        "sortBy" => lodash::sort_by(first, &[&path]),
        "orderBy" => lodash::order_by(first, &texts(second), &texts(third)),
        "slugify" => {
            let mut options = Slug::new();
            for (name, value) in second.to_object() {
                options = match (name.as_str(), &value) {
                    ("lower", _) => options.lower(),
                    ("strict", _) => options.strict(),
                    ("trim", _) => options.untrimmed(),
                    ("locale", locale) => options.locale(locale),
                    (_, replacement) => options.replacement(replacement),
                };
            }
            options.of(first)?.into()
        }
        "escapeHtml" => escaped_html(first).into(),
        name => panic!("{name} has no counterpart"),
    };
    Ok(Some(answer))
}

#[test]
fn packages_answer_the_same_as_in_node() {
    let Ok(zone) = std::env::var("TZ").and_then(|_| std::env::var("CASES_OF_ZONE")) else {
        for zone in ["Europe/Zurich", "America/St_Johns"] {
            let mut child = std::process::Command::new(std::env::current_exe().unwrap());
            child.env("TZ", zone).env("CASES_OF_ZONE", zone);
            let output = child.args(["--exact", "packages_answer_the_same_as_in_node"]);
            let output = output.output().unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success(), "{text}");
        }
        return;
    };
    let mut wrong = Vec::new();
    for line in CASES.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        if !case["zone"].is(&zone) {
            continue;
        }
        let expected = case.prop("answer").cloned();
        let expected = match (expected, case.prop("error")) {
            (_, Some(error)) => json!({ "error": error }).into(),
            (answer, None) => answer,
        };
        let own = answer(&case["name"].to_text(), &case["args"]);
        let own = own.unwrap_or_else(|error| {
            let error = format!("{}: {}", error.name, error.message);
            Some(json!({ "error": error }))
        });
        if !lodash::is_equal(&own, &expected) {
            wrong.push(format!("{line}\n  {}", stringify(&own)));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
