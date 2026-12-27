pub mod panel;

use serde::{Deserialize, Serialize};

use crate::calendar::dates::Day;
use crate::calendar::words::{self, DAY_MIN};

pub const MOST: usize = 300;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    pub due: Option<i64>,
    pub done: bool,
    pub added_ms: u64,
}

pub fn parse(text: &str, now: i64) -> Option<(String, Option<i64>)> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let today = Day::from_number(now.div_euclid(DAY_MIN));
    Some(match words::read(text, today, now) {
        Ok((what, at)) => (what, Some(at)),
        Err(_) => (text.into(), None),
    })
}

pub fn ordered(list: &[Todo]) -> Vec<Todo> {
    let mut out = list.to_vec();
    out.sort_by_key(|t| (t.done, t.done || t.due.is_none(), if t.done { 0 } else { t.due.unwrap_or(0) }, std::cmp::Reverse(t.added_ms)));
    out
}

pub fn overdue(t: &Todo, now: i64) -> bool {
    !t.done && t.due.is_some_and(|d| d < now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::words::Why;

    const TODAY: Day = Day { year: 2026, month: 12, day: 7 };

    fn now() -> i64 {
        TODAY.number() * DAY_MIN + 14 * 60 + 5
    }

    fn task(text: &str, due: Option<i64>, done: bool, added_ms: u64) -> Todo {
        Todo { text: text.into(), due, done, added_ms }
    }

    #[test]
    fn a_task_with_a_day_gets_that_day() {
        let (what, due) = parse("pay rent friday", now()).unwrap();
        assert_eq!(what, "Pay rent");
        assert_eq!(due.map(|d| d.div_euclid(DAY_MIN) - TODAY.number()), Some(4));
    }

    #[test]
    fn a_task_without_a_time_has_no_date() {
        assert_eq!(parse("  buy milk ", now()), Some(("buy milk".into(), None)));
        assert_eq!(parse("   ", now()), None);
    }

    #[test]
    fn a_time_that_is_over_keeps_the_words_without_a_date() {
        let text = "report today 9am";
        assert_eq!(words::read(text, TODAY, now()), Err(Why::Past));
        assert_eq!(parse(text, now()), Some((text.into(), None)));
    }

    #[test]
    fn open_tasks_come_first_dated_by_day_then_the_newest() {
        let list = [
            task("done old", None, true, 1),
            task("undated old", None, false, 2),
            task("friday", Some(now() + 4 * DAY_MIN), false, 3),
            task("done new", Some(now()), true, 4),
            task("undated new", None, false, 5),
            task("tomorrow", Some(now() + DAY_MIN), false, 6),
        ];
        let names: Vec<String> = ordered(&list).into_iter().map(|t| t.text).collect();
        assert_eq!(names, ["tomorrow", "friday", "undated new", "undated old", "done new", "done old"]);
    }

    #[test]
    fn only_open_tasks_past_their_time_are_overdue() {
        assert!(overdue(&task("late", Some(now() - 1), false, 0), now()));
        assert!(!overdue(&task("late but done", Some(now() - 1), true, 0), now()));
        assert!(!overdue(&task("later", Some(now() + 1), false, 0), now()));
        assert!(!overdue(&task("whenever", None, false, 0), now()));
    }
}
