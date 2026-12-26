mod format;
mod parse;

use crate::{
    get_date, get_day, get_full_year, get_hours, get_milliseconds, get_minutes, get_month,
    get_seconds, now_ms, set_date, set_full_year, set_hours, set_minutes, time_of, utc_time,
};

pub use format::{first_day, format, format_in, format_iso};
pub use parse::parse_iso;

const SECOND: f64 = 1000.0;
const MINUTE: f64 = 60.0 * SECOND;
const HOUR: f64 = 60.0 * MINUTE;
const DAY: f64 = 24.0 * HOUR;
const WEEK: f64 = 7.0 * DAY;
const START: [f64; 4] = [0.0, 0.0, 0.0, 0.0];
const END: [f64; 4] = [23.0, 59.0, 59.0, 999.0];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Duration {
    pub years: f64,
    pub months: f64,
    pub weeks: f64,
    pub days: f64,
    pub hours: f64,
    pub minutes: f64,
    pub seconds: f64,
}

macro_rules! steps {
    ($($add:ident $sub:ident |$date:ident, $amount:ident| $body:expr;)+) => {
        $(pub fn $add($date: f64, $amount: f64) -> f64 {
            $body
        }

        pub fn $sub(date: f64, amount: f64) -> f64 {
            $add(date, -amount)
        })+
    };
}

steps! {
    add_milliseconds sub_milliseconds |date, amount| moved(date, amount);
    add_seconds sub_seconds |date, amount| moved(date, amount * SECOND);
    add_minutes sub_minutes |date, amount| moved(date, amount * MINUTE);
    add_hours sub_hours |date, amount| moved(date, amount * HOUR);
    add_days sub_days |date, amount| match amount == 0.0 {
        true => date,
        false => set_date(date, [get_date(date) + amount]),
    };
    add_weeks sub_weeks |date, amount| add_days(date, amount * 7.0);
    add_months sub_months |date, amount| {
        if amount == 0.0 {
            return date;
        }
        let day = get_date(date);
        let last = crate::set_month(date, [get_month(date) + amount + 1.0, 0.0]);
        match day >= get_date(last) {
            true => last,
            false => set_full_year(date, [get_full_year(last), get_month(last), day]),
        }
    };
    add_quarters sub_quarters |date, amount| add_months(date, amount * 3.0);
    add_years sub_years |date, amount| add_months(date, amount * 12.0);
    add_business_days sub_business_days |date, amount| business_days(date, amount);
}

fn moved(date: f64, by: f64) -> f64 {
    time_of(date + by)
}

fn business_days(date: f64, amount: f64) -> f64 {
    if date.is_nan() || amount.is_nan() {
        return f64::NAN;
    }
    let hours = get_hours(date);
    let step = if amount < 0.0 { -1.0 } else { 1.0 };
    let is_from_weekend = is_weekend(date);
    let mut date = set_date(date, [get_date(date) + (amount / 5.0).trunc() * 7.0]);
    let mut rest = (amount % 5.0).abs();
    while rest > 0.0 {
        date = set_date(date, [get_date(date) + step]);
        if !is_weekend(date) {
            rest -= 1.0;
        }
    }
    if is_from_weekend && is_weekend(date) && amount != 0.0 {
        let by = match (get_day(date) == 6.0, step < 0.0) {
            (true, true) => 2.0,
            (true, false) => -1.0,
            (false, true) => 1.0,
            (false, false) => -2.0,
        };
        date = set_date(date, [get_date(date) + by]);
    }
    set_hours(date, [hours])
}

pub fn add(date: f64, duration: Duration) -> f64 {
    let Duration {
        years,
        months,
        weeks,
        days,
        hours,
        minutes,
        seconds,
    } = duration;
    let date = add_months(date, months + years * 12.0);
    let date = add_days(date, days + weeks * 7.0);
    moved(date, (seconds + (minutes + hours * 60.0) * 60.0) * SECOND)
}

pub fn sub(date: f64, duration: Duration) -> f64 {
    add(
        date,
        Duration {
            years: -duration.years,
            months: -duration.months,
            weeks: -duration.weeks,
            days: -duration.days,
            hours: -duration.hours,
            minutes: -duration.minutes,
            seconds: -duration.seconds,
        },
    )
}

pub fn difference_in_milliseconds(later: f64, earlier: f64) -> f64 {
    later - earlier
}

pub fn difference_in_seconds(later: f64, earlier: f64) -> f64 {
    whole((later - earlier) / SECOND)
}

pub fn difference_in_minutes(later: f64, earlier: f64) -> f64 {
    whole((later - earlier) / MINUTE)
}

pub fn difference_in_hours(later: f64, earlier: f64) -> f64 {
    whole((later - earlier) / HOUR)
}

pub fn difference_in_calendar_days(later: f64, earlier: f64) -> f64 {
    let day = |date: f64| {
        let start = start_of_day(date);
        let [year, month, day] = [get_full_year(start), get_month(start), get_date(start)];
        let clock = [
            get_hours(start),
            get_minutes(start),
            get_seconds(start),
            get_milliseconds(start),
        ];
        let [hours, minutes, seconds, milliseconds] = clock;
        set_utc_year(
            utc_time([2000.0, month, day, hours, minutes, seconds, milliseconds]),
            year,
            month,
            day,
        )
    };
    rounded((day(later) - day(earlier)) / DAY)
}

fn set_utc_year(time: f64, year: f64, month: f64, day: f64) -> f64 {
    crate::set_utc_full_year(time, [year, month, day])
}

pub fn difference_in_days(later: f64, earlier: f64) -> f64 {
    let sign = order(fields(later), fields(earlier));
    let days = difference_in_calendar_days(later, earlier).abs();
    let later = set_date(later, [get_date(later) - sign * days]);
    full(sign, days, order(fields(later), fields(earlier)) == -sign)
}

pub fn difference_in_weeks(later: f64, earlier: f64) -> f64 {
    whole(difference_in_days(later, earlier) / 7.0)
}

pub fn difference_in_calendar_months(later: f64, earlier: f64) -> f64 {
    difference_in_calendar_years(later, earlier) * 12.0 + get_month(later) - get_month(earlier)
}

pub fn difference_in_months(later: f64, earlier: f64) -> f64 {
    let sign = order([later], [earlier]);
    let months = difference_in_calendar_months(later, earlier).abs();
    if months < 1.0 {
        return 0.0;
    }
    let mut working = later;
    if get_month(working) == 1.0 && get_date(working) > 27.0 {
        working = set_date(working, [30.0]);
    }
    working = crate::set_month(working, [get_month(working) - sign * months]);
    let is_last_day = end_of_day(later) == end_of_month(later);
    let is_next_month = is_last_day && months == 1.0 && sign == 1.0;
    let is_partial = order([working], [earlier]) == -sign && !is_next_month;
    full(sign, months, is_partial)
}

pub fn difference_in_calendar_years(later: f64, earlier: f64) -> f64 {
    get_full_year(later) - get_full_year(earlier)
}

pub fn difference_in_years(later: f64, earlier: f64) -> f64 {
    let sign = order([later], [earlier]);
    let years = difference_in_calendar_years(later, earlier).abs();
    let same_year = |date| set_full_year(date, [1584.0]);
    let is_partial = order([same_year(later)], [same_year(earlier)]) == -sign;
    full(sign, years, is_partial)
}

fn full(sign: f64, difference: f64, is_partial: bool) -> f64 {
    sign * (difference - f64::from(u8::from(is_partial))) + 0.0
}

fn whole(number: f64) -> f64 {
    number.trunc() + 0.0
}

fn rounded(number: f64) -> f64 {
    (number + 0.5).floor()
}

fn fields(date: f64) -> [f64; 7] {
    [
        get_full_year(date),
        get_month(date),
        get_date(date),
        get_hours(date),
        get_minutes(date),
        get_seconds(date),
        get_milliseconds(date),
    ]
}

fn order<const N: usize>(left: [f64; N], right: [f64; N]) -> f64 {
    let mut pairs = left.into_iter().zip(right);
    match pairs.find(|(left, right)| left != right) {
        Some((left, right)) if left < right => -1.0,
        Some((left, right)) if left > right => 1.0,
        Some(_) => f64::NAN,
        None => 0.0,
    }
}

pub fn start_of_minute(date: f64) -> f64 {
    set_minutes(date, [get_minutes(date), 0.0, 0.0])
}

pub fn end_of_minute(date: f64) -> f64 {
    set_minutes(date, [get_minutes(date), 59.0, 999.0])
}

pub fn start_of_hour(date: f64) -> f64 {
    set_minutes(date, [0.0, 0.0, 0.0])
}

pub fn end_of_hour(date: f64) -> f64 {
    set_minutes(date, [59.0, 59.0, 999.0])
}

pub fn start_of_day(date: f64) -> f64 {
    set_hours(date, START)
}

pub fn end_of_day(date: f64) -> f64 {
    set_hours(date, END)
}

pub fn start_of_today() -> f64 {
    start_of_day(now_ms())
}

pub fn end_of_today() -> f64 {
    end_of_day(now_ms())
}

pub fn start_of_week(date: f64, first_day: f64) -> f64 {
    let day = (get_day(date) - first_day).rem_euclid(7.0);
    set_hours(set_date(date, [get_date(date) - day]), START)
}

pub fn end_of_week(date: f64, first_day: f64) -> f64 {
    let day = (get_day(date) - first_day).rem_euclid(7.0);
    set_hours(set_date(date, [get_date(date) + 6.0 - day]), END)
}

pub fn start_of_month(date: f64) -> f64 {
    set_hours(set_date(date, [1.0]), START)
}

pub fn end_of_month(date: f64) -> f64 {
    let year = get_full_year(date);
    set_hours(set_full_year(date, [year, get_month(date) + 1.0, 0.0]), END)
}

pub fn start_of_quarter(date: f64) -> f64 {
    let month = get_month(date);
    set_hours(crate::set_month(date, [month - month % 3.0, 1.0]), START)
}

pub fn end_of_quarter(date: f64) -> f64 {
    let month = get_month(date);
    set_hours(
        crate::set_month(date, [month - month % 3.0 + 3.0, 0.0]),
        END,
    )
}

pub fn start_of_year(date: f64) -> f64 {
    set_hours(set_full_year(date, [get_full_year(date), 0.0, 1.0]), START)
}

pub fn end_of_year(date: f64) -> f64 {
    set_hours(
        set_full_year(date, [get_full_year(date) + 1.0, 0.0, 0.0]),
        END,
    )
}

pub fn compare_asc(left: f64, right: f64) -> f64 {
    match left - right {
        difference if difference == 0.0 || difference.is_nan() => difference,
        difference => difference.signum(),
    }
}

pub fn compare_desc(left: f64, right: f64) -> f64 {
    compare_asc(right, left)
}

pub fn is_past(date: f64) -> bool {
    date < now_ms()
}

pub fn is_future(date: f64) -> bool {
    date > now_ms()
}

pub fn is_today(date: f64) -> bool {
    is_same_day(date, now_ms())
}

pub fn is_same_day(left: f64, right: f64) -> bool {
    start_of_day(left) == start_of_day(right)
}

pub fn is_same_month(left: f64, right: f64) -> bool {
    is_same_year(left, right) && get_month(left) == get_month(right)
}

pub fn is_same_year(left: f64, right: f64) -> bool {
    get_full_year(left) == get_full_year(right)
}

pub fn is_weekend(date: f64) -> bool {
    [0.0, 6.0].contains(&get_day(date))
}

pub fn is_within_interval(date: f64, start: f64, end: f64) -> bool {
    let is_backwards = start > end;
    let (start, end) = if is_backwards {
        (end, start)
    } else {
        (start, end)
    };
    date >= start && date <= end
}

pub fn latest<const N: usize>(dates: [f64; N]) -> f64 {
    ends_with(&dates, |known, date| known < date)
}

pub fn earliest<const N: usize>(dates: [f64; N]) -> f64 {
    ends_with(&dates, |known, date| known > date)
}

fn ends_with(dates: &[f64], is_better: impl Fn(f64, f64) -> bool) -> f64 {
    let mut known = f64::NAN;
    for (at, date) in dates.iter().enumerate() {
        if at == 0 || date.is_nan() || is_better(known, *date) {
            known = *date;
        }
    }
    known
}

pub fn get_iso_week(date: f64) -> f64 {
    week_of(date, 1.0, 4.0).0
}

pub fn get_week(date: f64) -> f64 {
    week_of(date, 0.0, 1.0).0
}

pub fn get_quarter(date: f64) -> f64 {
    (get_month(date) / 3.0).floor() + 1.0
}

pub fn get_day_of_year(date: f64) -> f64 {
    difference_in_calendar_days(date, start_of_year(date)) + 1.0
}

pub fn get_days_in_month(date: f64) -> f64 {
    get_date(end_of_month(date))
}

fn week_of(date: f64, first_day: f64, first_date: f64) -> (f64, f64) {
    let start = |year: f64| {
        let first = set_full_year(0.0, [year, 0.0, first_date]);
        start_of_week(set_hours(first, START), first_day)
    };
    let year = get_full_year(date);
    let year = match date {
        date if date >= start(year + 1.0) => year + 1.0,
        date if date >= start(year) => year,
        _ => year - 1.0,
    };
    let weeks = (start_of_week(date, first_day) - start(year)) / WEEK;
    (rounded(weeks) + 1.0, year)
}

pub fn set_month(date: f64, month: f64) -> f64 {
    let middle = set_full_year(0.0, [get_full_year(date), month, 15.0]);
    let days = get_days_in_month(set_hours(middle, START));
    crate::set_month(date, [month, get_date(date).min(days)])
}

pub fn from_unix_time(seconds: f64) -> f64 {
    time_of(seconds * SECOND)
}

pub fn get_unix_time(date: f64) -> f64 {
    whole(date / SECOND)
}
