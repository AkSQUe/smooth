//! How many unread messages a program has. Few say it to Windows; some write it in the title of their window.

/// How the ids and program files of messengers call themselves.
const MESSENGERS: [&str; 18] = [
    "telegram",
    "telegramdesktop",
    "whatsapp",
    "whatsappdesktop",
    "viber",
    "signal",
    "discord",
    "slack",
    "teams",
    "msteams",
    "weixin",
    "wechat",
    "messenger",
    "skype",
    "skypeapp",
    "threema",
    "zalo",
    "riot",
];

/// Is this the id or the program file of a messenger? What others announce is mostly not a message.
pub fn messenger(id: &str) -> bool {
    id.split(|c: char| !c.is_alphanumeric()).any(|w| MESSENGERS.iter().any(|m| w.eq_ignore_ascii_case(m)))
}

/// `(15) Olek` of Telegram, `Signal (3)` of Signal. Anything else in brackets may belong to the name of a chat.
pub fn in_title(title: &str) -> Option<u32> {
    let t = title.trim();
    if let Some((n, _)) = t.strip_prefix('(').and_then(|t| t.split_once(')')) {
        return number(n);
    }
    let (name, n) = t.strip_suffix(')')?.rsplit_once('(')?;
    MESSENGERS.iter().any(|m| name.trim().eq_ignore_ascii_case(m)).then(|| number(n))?
}
/// `99+` says that there are more than that.
fn number(s: &str) -> Option<u32> {
    match s.strip_suffix('+') {
        Some(n) => Some(n.parse::<u32>().ok()?.saturating_add(1)),
        None => s.parse().ok(),
    }
}

/// The number in what a packaged app told Windows, `<badge value="46"/>`. A sign instead of a number is none.
pub fn badge(xml: &str) -> Option<u32> {
    let v = xml.split_once("<badge")?.1.split_once("value=")?.1;
    let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    match v[1..].split_once(quote)?.0 {
        "none" => Some(0),
        n => n.parse().ok(),
    }
}

/// Short enough for the corner of an icon.
pub fn short(n: u32) -> String {
    if n > 99 {
        "99+".into()
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_messengers_by_their_ids() {
        for id in [
            "Telegram.TelegramDesktop",
            "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App",
            r"C:\Users\a\AppData\Local\Viber\Viber.exe",
            "org.whispersystems.signal-desktop",
            "MSTeams_8wekyb3d8bbwe!MSTeams",
        ] {
            assert!(messenger(id), "{id}");
        }
        for id in ["", "MSEdge", "Claude_pzs8sxrjxfjjc!Claude", "WhirlwindFX.SignalRgb", "Microsoft.Office.OUTLOOK.EXE.15"] {
            assert!(!messenger(id), "{id}");
        }
    }
    #[test]
    fn reads_the_number_in_a_title() {
        for (t, n) in [("(15) Olek", Some(15)), ("(99+) Discord", Some(100)), ("Signal (3)", Some(3)), ("Telegram (7)", Some(7))] {
            assert_eq!(in_title(t), n, "{t}");
        }
        for t in ["", "(", ")", "()", "Olek", "Class of (2024)", "(old) Olek", "(-1) Olek", "(99999999999) Olek"] {
            assert_eq!(in_title(t), None, "{t}");
        }
    }
    #[test]
    fn reads_what_an_app_told_windows() {
        for (x, n) in [(r#"<badge value="46"/>"#, Some(46)), ("<badge version='1' value='0'/>", Some(0)), (r#"<badge value="none"/>"#, Some(0))] {
            assert_eq!(badge(x), n, "{x}");
        }
        for x in ["", "<badge", "<badge/>", "<badge value=", r#"<badge value="alert"/>"#, r#"<badge value="4"#, "<badge value=ą"] {
            assert_eq!(badge(x), None, "{x}");
        }
    }
    #[test]
    fn stays_short() {
        assert_eq!([1, 99, 100].map(short), ["1", "99", "99+"]);
    }
}
