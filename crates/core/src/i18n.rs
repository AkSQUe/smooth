//! English is the source language; the key is the English text itself.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Tongue {
    English,
    Polish,
    Ukrainian,
}
use Tongue::*;

static TONGUE: AtomicU8 = AtomicU8::new(English as u8);

pub fn speak(t: Tongue) {
    TONGUE.store(t as u8, Ordering::Relaxed);
}
pub fn tongue() -> Tongue {
    [English, Polish, Ukrainian][TONGUE.load(Ordering::Relaxed) as usize]
}
/// For others that are asked for something in our language.
pub fn code() -> &'static str {
    match tongue() {
        English => "en",
        Polish => "pl",
        Ukrainian => "uk",
    }
}

type Table = HashMap<&'static str, &'static str>;
fn table(t: Tongue) -> Option<&'static Table> {
    static PL: OnceLock<Table> = OnceLock::new();
    static UK: OnceLock<Table> = OnceLock::new();
    let read = |s: &'static str| s.lines().filter_map(|l| l.split_once(" = ")).collect();
    match t {
        English => None,
        Polish => Some(PL.get_or_init(|| read(include_str!("pl.txt")))),
        Ukrainian => Some(UK.get_or_init(|| read(include_str!("uk.txt")))),
    }
}

pub fn tr(en: &'static str) -> &'static str {
    table(tongue()).and_then(|t| t.get(en).copied()).unwrap_or(en)
}
/// In every language.
pub fn known(en: &str) -> bool {
    [Polish, Ukrainian].into_iter().filter_map(table).all(|t| t.contains_key(en))
}

/// `1 window` and the like, which only Ukrainian keeps in its file.
pub fn has_plural(key: &str) -> bool {
    table(Ukrainian).is_some_and(|t| t.contains_key(key))
}

/// A number the way it is written here: with a comma, except in English.
pub fn number(s: String) -> String {
    if tongue() == English {
        s
    } else {
        s.replace('.', ",")
    }
}
/// Short units of time and speed. Only Ukrainian has its own.
pub fn unit(u: &'static str) -> &'static str {
    unit_in(tongue(), u)
}
pub(crate) fn unit_in(t: Tongue, u: &'static str) -> &'static str {
    match (t, u) {
        (Ukrainian, "d") => " дн",
        (Ukrainian, "h") => " год",
        (Ukrainian, "m") => " хв",
        (Ukrainian, "min") => "хв",
        (Ukrainian, "s") => " с",
        (Ukrainian, "km/h") => "км/год",
        _ => u,
    }
}

/// `n` of something, with Polish plural forms: `plural(5, "app", "apps", ["aplikacja", "aplikacje", "aplikacji"])`.
/// The Ukrainian ones are in `uk.txt`, as `1 app = програма | програми | програм`.
pub fn plural(n: u64, one: &str, many: &str, pl: [&str; 3]) -> String {
    plural_in(tongue(), n, one, many, pl)
}
fn plural_in(t: Tongue, n: u64, one: &str, many: &str, pl: [&str; 3]) -> String {
    let few = matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14);
    let english = if n == 1 { one } else { many };
    let word = match t {
        English => english,
        Polish => pl[if n == 1 { 0 } else { 2 - few as usize }],
        Ukrainian => {
            // 21 goes like 1, unlike in Polish.
            let form = if n % 10 == 1 && n % 100 != 11 { 0 } else { 2 - few as usize };
            table(t).and_then(|t| t.get(format!("1 {one}").as_str())?.split(" | ").nth(form)).unwrap_or(english)
        }
    };
    format!("{n} {word}")
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_PL: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
const MONTHS_PL_NOM: [&str; 12] = ["Styczeń", "Luty", "Marzec", "Kwiecień", "Maj", "Czerwiec", "Lipiec", "Sierpień", "Wrzesień", "Październik", "Listopad", "Grudzień"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAYS_PL: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const SHORT_PL: [&str; 7] = ["pon.", "wt.", "śr.", "czw.", "pt.", "sob.", "niedz."];

const MONTHS_UK: [&str; 12] = ["січня", "лютого", "березня", "квітня", "травня", "червня", "липня", "серпня", "вересня", "жовтня", "листопада", "грудня"];
const MONTHS_UK_NOM: [&str; 12] = ["Січень", "Лютий", "Березень", "Квітень", "Травень", "Червень", "Липень", "Серпень", "Вересень", "Жовтень", "Листопад", "Грудень"];
const DAYS_UK: [&str; 7] = ["понеділок", "вівторок", "середа", "четвер", "п’ятниця", "субота", "неділя"];
const SHORT_UK: [&str; 7] = ["пн", "вт", "ср", "чт", "пт", "сб", "нд"];

pub fn weekday(w: usize) -> &'static str {
    weekday_in(tongue(), w)
}
fn weekday_in(t: Tongue, w: usize) -> &'static str {
    match t {
        English => DAYS[w % 7],
        Polish => DAYS_PL[w % 7],
        Ukrainian => DAYS_UK[w % 7],
    }
}
pub fn weekday_short(w: usize) -> &'static str {
    match tongue() {
        English => &DAYS[w % 7][..3],
        Polish => SHORT_PL[w % 7],
        Ukrainian => SHORT_UK[w % 7],
    }
}
pub fn month(m: u8) -> &'static str {
    let i = (m.max(1) as usize - 1) % 12;
    match tongue() {
        English => MONTHS[i],
        Polish => MONTHS_PL_NOM[i],
        Ukrainian => MONTHS_UK_NOM[i],
    }
}
/// Polish and Ukrainian names of days are written small, but not at the beginning of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// `Thursday, December 24` / `czwartek, 24 grudnia`.
pub fn long_date(d: crate::date::Date) -> String {
    long_date_in(tongue(), d)
}
fn long_date_in(t: Tongue, d: crate::date::Date) -> String {
    let i = (d.m.max(1) as usize - 1) % 12;
    let day = weekday_in(t, d.weekday());
    match t {
        English => format!("{day}, {} {}", MONTHS[i], d.d),
        Polish => format!("{day}, {} {}", d.d, MONTHS_PL[i]),
        Ukrainian => format!("{day}, {} {}", d.d, MONTHS_UK[i]),
    }
}

// The language is one for the whole program and tests run side by side, so they name the one they mean.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    #[test]
    fn plurals_and_dates() {
        let f = |t, n| plural_in(t, n, "window", "windows", ["okno", "okna", "okien"]);
        assert_eq!([1, 2].map(|n| f(English, n)), ["1 window", "2 windows"]);
        assert_eq!([1, 3, 5, 12, 21, 22].map(|n| f(Polish, n)), ["1 okno", "3 okna", "5 okien", "12 okien", "21 okien", "22 okna"]);
        assert_eq!([1, 3, 5, 11, 12, 21, 22, 111].map(|n| f(Ukrainian, n)), ["1 вікно", "3 вікна", "5 вікон", "11 вікон", "12 вікон", "21 вікно", "22 вікна", "111 вікон"]);
        assert_eq!((0..7).map(|d| capital(weekday_in(Polish, d))).collect::<String>(), "PoniedziałekWtorekŚrodaCzwartekPiątekSobotaNiedziela");
        assert_eq!([English, Polish, Ukrainian].map(|t| long_date_in(t, Date::new(2026, 12, 24))), ["Thursday, December 24", "czwartek, 24 grudnia", "четвер, 24 грудня"]);
    }
    #[test]
    fn every_language_has_the_same_texts() {
        let (pl, uk) = (table(Polish).unwrap(), table(Ukrainian).unwrap());
        let plurals = uk.iter().filter(|t| t.0.starts_with("1 "));
        assert!(plurals.clone().all(|t| t.1.split(" | ").count() == 3));
        let only = |a: &Table, b: &Table| a.keys().filter(|k| !k.starts_with("1 ") && !b.contains_key(*k)).copied().collect::<Vec<_>>();
        assert_eq!((only(pl, uk), only(uk, pl)), (vec![], vec![]));
        for (en, t) in pl.iter().chain(uk) {
            assert_eq!(en.matches("{}").count(), t.matches("{}").count(), "{en}");
            assert!(!t.trim().is_empty(), "{en}");
        }
    }
}
