//! The sessions of the Claude app: which of them a notification is about, and the address that opens it.

/// What the app writes down about one session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub id: String,
    pub title: String,
    /// Unix seconds.
    pub active: i64,
}

impl Session {
    /// From the file the app keeps for it.
    pub fn read(id: &str, json: &str) -> Option<Session> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        let active = ["lastTurnEdgeAt", "lastActivityAt"].iter().find_map(|k| v.get(k)?.as_i64())? / 1000;
        Some(Session { id: id.into(), title: v.get("title")?.as_str()?.into(), active })
    }
}

/// Titles shorter than this turn up in other texts by chance.
const TELLING: usize = 6;

/// Whether a notification comes from the Claude app.
pub fn sent(aumid: &str) -> bool {
    aumid.starts_with("Claude_") && aumid.ends_with("!Claude")
}

/// The notification does not say where it leads, only what the session is called. Of several with that name it
/// is the one that was active when the notification came.
pub fn session<'a>(title: &str, body: &str, at: i64, all: &'a [Session]) -> Option<&'a Session> {
    let lines = || std::iter::once(title).chain(body.lines()).map(str::trim);
    let nearest = |s: &&Session| (s.active - at).abs();
    let named = all.iter().filter(|s| !s.title.trim().is_empty() && lines().any(|l| l == s.title.trim()));
    named.min_by_key(nearest).or_else(|| {
        let within = |s: &&Session| s.title.trim().chars().count() >= TELLING && lines().any(|l| l.contains(s.title.trim()));
        all.iter().filter(within).min_by_key(|s| (std::cmp::Reverse(s.title.trim().len()), nearest(s)))
    })
}

/// The address that shows a session in the app, the one its own menus use; it ignores `claude://code/<id>`.
/// `None` for an id that is not one.
pub fn link(id: &str) -> Option<String> {
    let rest = id.strip_prefix("local_")?;
    let fine = (1..=64).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    fine.then(|| format!("claude://code/continue?session={id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(id: &str, title: &str, active: i64) -> Session {
        Session { id: id.into(), title: title.into(), active }
    }
    #[test]
    fn reads_what_the_app_wrote() {
        assert_eq!(Session::read("a", r#"{"title":"Fix","lastActivityAt":5000,"lastTurnEdgeAt":3000,"x":[]}"#), Some(s("a", "Fix", 3)));
        assert_eq!(Session::read("a", r#"{"title":"Fix","lastActivityAt":5000}"#), Some(s("a", "Fix", 5)));
        for bad in ["", "[]", "{}", r#"{"title":"Fix"}"#, r#"{"title":5,"lastActivityAt":1}"#] {
            assert_eq!(Session::read("a", bad), None, "{bad}");
        }
    }
    #[test]
    fn finds_the_session_by_its_title() {
        let all = [s("a", "Fix the bar", 100), s("b", "Write docs", 200), s("c", "", 100)];
        let id = |t: &str, b: &str| session(t, b, 100, &all).map(|s| s.id.as_str());
        assert_eq!(id("Fix the bar", "Done"), Some("a"));
        assert_eq!(id("Claude", "Write docs\nneeds an answer"), Some("b"));
        assert_eq!(id("Claude needs you", "in “Write docs” since 5 pm"), Some("b"));
        assert_eq!(id("Something else", ""), None);
        assert_eq!(id("", ""), None);
    }
    #[test]
    fn of_the_same_name_takes_the_one_that_was_active_then() {
        let all = [s("old", "Review", 10), s("then", "Review", 990), s("later", "Review", 5000)];
        assert_eq!(session("Review", "", 1000, &all).unwrap().id, "then");
    }
    #[test]
    fn a_whole_title_wins_and_short_ones_do_not_match_by_chance() {
        let all = [s("short", "Bar", 100), s("part", "Fix the bar", 100), s("all", "Fix the bar at last", 0)];
        assert_eq!(session("Fix the bar at last", "", 100, &all).unwrap().id, "all");
        assert_eq!(session("Now: Fix the bar at last!", "", 100, &all).unwrap().id, "all");
        assert_eq!(session("Bars are open", "", 100, &all), None);
    }
    #[test]
    fn only_real_ids_become_addresses() {
        assert_eq!(link("local_a0-b1").as_deref(), Some("claude://code/continue?session=local_a0-b1"));
        for bad in ["", "local_", "a0", "local_a/../b", "local_a?x=1", "local_ą"] {
            assert_eq!(link(bad), None, "{bad}");
        }
        assert!(sent("Claude_pzs8sxrjxfjjc!Claude") && !sent("Claudette") && !sent(""));
    }
}
