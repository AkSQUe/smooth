//! What a notification says and shows, taken from its original text (XML).

/// The words in it, one entry for each piece of text that is not empty.
pub fn lines(xml: &str) -> Vec<String> {
    let mut out = vec![];
    // Buttons and fields come after the visible part.
    let mut rest = &xml[..xml.find("</visual").unwrap_or(xml.len())];
    while let Some(i) = rest.find("<text") {
        rest = &rest[i + 5..];
        let Some(end) = end_of_tag(rest) else { break };
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        rest = after;
        if tag.ends_with('/') || !tag.is_empty() && !tag.starts_with(char::is_whitespace) {
            continue;
        }
        let Some(n) = after.find("</text") else { break };
        let words = match after[..n].trim().strip_prefix("<![CDATA[").and_then(|t| t.strip_suffix("]]>")) {
            Some(t) => t.trim().to_string(),
            None => plain(&after[..n]).trim().to_string(),
        };
        rest = &after[n..];
        if !words.is_empty() {
            // However a file ends its lines, XML has only one way.
            out.push(words.replace("\r\n", "\n"));
        }
    }
    out
}
/// A `>` inside of quotes does not end a tag.
fn end_of_tag(s: &str) -> Option<usize> {
    let mut quote = None;
    s.char_indices().find_map(|(i, c)| {
        match (quote, c) {
            (None, '>') => return Some(i),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if q == c => quote = None,
            _ => {}
        }
        None
    })
}

/// A picture shown beside the words, usually whoever wrote them.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub path: String,
    pub round: bool,
}

/// The picture that stands in for the app's icon, if it is a file on this PC.
pub fn face(xml: &str) -> Option<Face> {
    let mut rest = xml;
    while let Some(i) = rest.find("<image") {
        rest = &rest[i + 6..];
        let tag = &rest[..rest.find('>')?];
        if attr(tag, "placement").is_some_and(|p| p.eq_ignore_ascii_case("appLogoOverride")) {
            let path = file(&attr(tag, "src")?)?;
            return Some(Face { path, round: attr(tag, "hint-crop").is_some_and(|c| c.eq_ignore_ascii_case("circle")) });
        }
    }
    None
}

/// Where a click on it leads, if that is an address anybody can open. Everything else in `launch` is
/// for the program that sent it.
pub fn link(xml: &str) -> Option<String> {
    let rest = &xml[xml.find("<toast")? + 6..];
    let tag = &rest[..end_of_tag(rest)?];
    if !tag.starts_with(char::is_whitespace) || !attr(tag, "activationType")?.eq_ignore_ascii_case("protocol") {
        return None;
    }
    attr(tag, "launch").filter(|l| is_link(l))
}
/// What the program that sent it wants to hear when it is clicked, which may be nothing at all. `None` when
/// a click is not for the program.
pub fn launch(xml: &str) -> Option<String> {
    let rest = &xml[xml.find("<toast")? + 6..];
    let tag = &rest[..end_of_tag(rest)?];
    if attr(tag, "activationType").is_some_and(|t| t.eq_ignore_ascii_case("protocol")) {
        return None;
    }
    Some(attr(tag, "launch").unwrap_or_default())
}
/// The class that hears about the clicks, from the manifest of a package.
pub fn activator(manifest: &str) -> Option<String> {
    let rest = &manifest[manifest.find("ToastNotificationActivation")?..];
    attr(&rest[..end_of_tag(rest)?], "ToastActivatorCLSID")
}

/// What can be done about a notification without opening it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asks {
    pub buttons: Vec<Button>,
    pub reply: Option<Reply>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: String,
    pub does: Does,
    /// It belongs to the field and sends what is written there.
    pub sends: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Does {
    /// An address anybody can open.
    Open(String),
    /// The program that sent it is told these words. `front`: it may want to show a window then.
    Tell { args: String, front: bool },
}
/// A field for an answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    /// What the program calls it.
    pub id: String,
    pub hint: String,
}
impl Asks {
    pub fn is_empty(&self) -> bool {
        self.buttons.is_empty() && self.reply.is_none()
    }
    /// Whether any of it is for the program that sent it.
    pub fn tells(&self) -> bool {
        self.buttons.iter().any(|b| matches!(b.does, Does::Tell { .. }))
    }
    /// What is left when that program cannot be told anything.
    pub fn unheard(mut self) -> Self {
        self.buttons.retain(|b| matches!(b.does, Does::Open(_)));
        self.reply = None;
        self
    }
    /// The button that Enter in the field stands for. With several to choose from it is nobody's guess.
    pub fn sender(&self) -> Option<usize> {
        self.buttons.iter().position(|b| b.sends).or((self.buttons.len() == 1).then_some(0))
    }
}
/// The buttons and the field of a notification. One with something to choose from a list, or with several fields, has
/// none: pressing a button would send choices that nobody has seen.
pub fn asks(xml: &str) -> Asks {
    let Some(i) = xml.find("<actions") else { return Asks::default() };
    let mut rest = &xml[i + 8..];
    rest = &rest[..rest.find("</actions").unwrap_or(rest.len())];
    let (mut buttons, mut fields) = (vec![], vec![]);
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        let Some(end) = end_of_tag(rest) else { break };
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        let is = |name: &str, value: &str| attr(tag, name).is_some_and(|v| v.eq_ignore_ascii_case(value));
        match tag.split_whitespace().next() {
            Some("input") => fields.push(is("type", "text").then(|| Reply { id: attr(tag, "id").unwrap_or_default(), hint: attr(tag, "placeHolderContent").unwrap_or_default() })),
            // The others are for the menu of the notification, or for Windows itself.
            Some("action") if !is("placement", "contextMenu") && !is("activationType", "system") => {
                // Some have a picture instead of words, and the words in a bubble.
                let Some(label) = ["content", "hint-toolTip"].iter().filter_map(|n| attr(tag, n)).find(|l| !l.trim().is_empty()) else { continue };
                let args = attr(tag, "arguments").unwrap_or_default();
                let does = match is("activationType", "protocol") {
                    true if is_link(&args) => Does::Open(args),
                    true => continue,
                    false => Does::Tell { args, front: !is("activationType", "background") },
                };
                buttons.push((label.trim().to_string(), does, attr(tag, "hint-inputId")));
            }
            _ => {}
        }
    }
    let reply = match &mut fields[..] {
        [] => None,
        [one] if one.is_some() => one.take(),
        _ => return Asks::default(),
    };
    let sends = |to: Option<String>| to.is_some() && to == reply.as_ref().map(|r| r.id.clone());
    let asks = Asks { buttons: buttons.into_iter().map(|(label, does, to)| Button { label, does, sends: sends(to) }).collect(), reply: reply.clone() };
    // A field is of no use when nothing sends it.
    if asks.tells() {
        asks
    } else {
        asks.unheard()
    }
}
/// `ms-settings:…` or `https://…`, but no file and nothing that starts a program by its path.
fn is_link(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else { return false };
    // One letter is a drive.
    let named = scheme.len() > 1 && scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    named && !["file", "shell"].iter().any(|n| scheme.eq_ignore_ascii_case(n))
}

/// One attribute after the other, so that nothing inside of a value is taken for one.
fn attr(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    loop {
        let (key, v) = rest.split_once('=')?;
        let v = v.trim_start();
        let q = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (v, after) = v[1..].split_once(q)?;
        if key.split_whitespace().next_back() == Some(name) {
            return Some(plain(v));
        }
        rest = after;
    }
}
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').unwrap_or(0);
        let c = match rest.get(1..end).unwrap_or("") {
            "quot" => Some('"'),
            "apos" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            n => n.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
        };
        // Whatever it is instead stays as it is.
        out.push(c.unwrap_or('&'));
        rest = &rest[if c.is_some() { end + 1 } else { 1 }..];
    }
    out + rest
}
/// `C:\…` or `file:///C:/…`. Whatever would have to be fetched is left alone.
fn file(src: &str) -> Option<String> {
    let p = match src.get(..5) {
        Some(f) if f.eq_ignore_ascii_case("file:") => decode(src[5..].trim_start_matches('/')),
        _ => src.to_string(),
    };
    let p = p.replace('/', "\\");
    let b = p.as_bytes();
    (b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\').then_some(p)
}
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(c)) => {
                out.push(c);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_words() {
        let xml = &r#"<toast launch="a>b"><visual><binding template="ToastGeneric"><text hint-maxLines="1"> Ola &amp; Jan </text><text/><text></text>
            <image src="x"/><group><subgroup><text id='2' lang="a>b">1 &lt; 2 &#380;&#x142;&nbsp;</text></subgroup></group><text><![CDATA[a & b]]></text><text>c{end}d</text></binding></visual>
            <actions><input id="r" type="text"/><action content="x"/><text>no</text></actions></toast>"#
            .replace("{end}", "\r\n");
        assert_eq!(lines(xml), ["Ola & Jan", "1 < 2 żł&nbsp;", "a & b", "c\nd"]);
        for x in ["", "<text", "<text>", "<text>ą", "<texts>a</texts>", "<text a=\"", "<toast><visual/></toast>", "&", "<text>&</text"] {
            assert!(lines(x).iter().all(|l| l == "&"), "{x}");
        }
    }
    #[test]
    fn finds_who_wrote() {
        let f = |p: &str, round| Some(Face { path: p.into(), round });
        assert_eq!(face(r#"<toast><image placement="hero" src="C:\a.png"/><image placement="appLogoOverride" hint-crop="circle" src="C:\b &amp; c.png"/></toast>"#), f(r"C:\b & c.png", true));
        assert_eq!(face("<image src='file:///C%3A%5CTemp%5Cz%C4%85b.png' placement = 'appLogoOverride'/>"), f(r"C:\Temp\ząb.png", false));
        assert_eq!(face(r#"<image id="1" placement="appLogoOverride" src="C:\Temp/x"/>"#), f(r"C:\Temp\x", false));
    }
    #[test]
    fn finds_where_a_click_leads() {
        let to = |l: &str| Some(l.to_string());
        assert_eq!(link(r#"<toast activationType="protocol" launch="ms-settings:printers"><visual/></toast>"#), to("ms-settings:printers"));
        assert_eq!(link("<?xml version='1.0'?><toast launch='https://example.com/?a=1&amp;b=>' scenario='reminder' activationType = 'Protocol'/>"), to("https://example.com/?a=1&b=>"));
        for x in [
            "",
            "<toast",
            "<toast>",
            "<toasts activationType=\"protocol\" launch=\"a-b:c\"/>",
            // Only the program itself knows what this means.
            r#"<toast launch="ms-settings:printers"/>"#,
            r#"<toast activationType="foreground" launch="ms-settings:printers"/>"#,
            r#"<toast activationType="protocol"/>"#,
            // A button leads somewhere else than the notification.
            r#"<toast><actions><action activationType="protocol" launch="ms-settings:printers"/></actions></toast>"#,
            // Nothing that would start a program or open a file.
            r#"<toast activationType="protocol" launch=""/>"#,
            r#"<toast activationType="protocol" launch="calc.exe"/>"#,
            r#"<toast activationType="protocol" launch="C:\Windows\notepad.exe"/>"#,
            r#"<toast activationType="protocol" launch="\\server\a.exe"/>"#,
            r#"<toast activationType="protocol" launch="File:///C:/Windows/notepad.exe"/>"#,
            r#"<toast activationType="protocol" launch="shell:AppsFolder\x"/>"#,
            r#"<toast activationType="protocol" launch=" ms-settings:printers"/>"#,
            r#"<toast activationType="protocol" launch="1a:b"/>"#,
        ] {
            assert_eq!(link(x), None, "{x}");
        }
    }
    #[test]
    fn finds_what_the_program_wants_to_hear() {
        let is = |x: &str, l: &str| assert_eq!(launch(x).as_deref(), Some(l), "{x}");
        // A browser: only it knows which page and which message of it that is.
        is(
            r##"<toast launch="0|0|Default|Chrome|0|https://a.com/|p#https://a.com/#1x&amp;y" displayTimestamp="2026-12-27T01:30:52Z"><visual/></toast>"##,
            "0|0|Default|Chrome|0|https://a.com/|p#https://a.com/#1x&y",
        );
        is(r#"<toast activationType="foreground" launch="a>b"/>"#, "a>b");
        is(r#"<toast><actions><action launch="no"/></actions></toast>"#, "");
        for x in ["", "<toast", r#"<toast activationType="Protocol" launch="https://a.com"/>"#] {
            assert_eq!(launch(x), None, "{x}");
        }
        let m = r#"<Package><desktop:Extension Category="windows.toastNotificationActivation"><desktop:ToastNotificationActivation ToastActivatorCLSID="628ACE20-B77A-456F-A88D-547DB6CEEDD5" /></desktop:Extension></Package>"#;
        assert_eq!(activator(m).as_deref(), Some("628ACE20-B77A-456F-A88D-547DB6CEEDD5"));
        assert_eq!(activator("<Package/>"), None);
    }
    #[test]
    fn finds_the_buttons() {
        let tell = |label: &str, args: &str, front, sends| Button { label: label.into(), does: Does::Tell { args: args.into(), front }, sends };
        // A browser: a button of the page, and an entry for the menu.
        let web = r#"<toast launch="a"><visual/><actions><action content="Read &amp; done" arguments="1|0|x>y" activationType="foreground"/><action content="Settings" placement="contextMenu" activationType="foreground" arguments="2"/></actions></toast>"#;
        assert_eq!(asks(web), Asks { buttons: vec![tell("Read & done", "1|0|x>y", true, false)], reply: None });
        // Outlook: pictures with the words in a bubble.
        let mail = r#"<toast><actions><action activationType="background" arguments="F1" content="" hint-toolTip="Flag" imageUri="file:///C:/a.png"/><action activationType="background" arguments="X1" content="" hint-toolTip="Delete"/></actions></toast>"#;
        assert_eq!(asks(mail), Asks { buttons: vec![tell("Flag", "F1", false, false), tell("Delete", "X1", false, false)], reply: None });
        assert_eq!(asks(mail).sender(), None);
        // A messenger.
        let chat = r#"<toast><actions><input id="box" type="text" placeHolderContent="Write back"></input><action content="Like" arguments="like"/><action content="Send" arguments="send content='no'" activationType="background" hint-inputId="box"/></actions></toast>"#;
        let a = asks(chat);
        assert_eq!(a.buttons, [tell("Like", "like", true, false), tell("Send", "send content='no'", false, true)]);
        assert_eq!((a.sender(), a.reply.clone()), (Some(1), Some(Reply { id: "box".into(), hint: "Write back".into() })));
        assert!(a.unheard().is_empty());
        // An address works without the program, but nothing that starts one.
        let links = r#"<toast><actions><input id="r" type="text"/><action content="a" activationType="protocol" arguments="https://a.com"/><action content="b" activationType="protocol" arguments="C:\a.exe"/></actions></toast>"#;
        assert_eq!(asks(links), Asks { buttons: vec![Button { label: "a".into(), does: Does::Open("https://a.com".into()), sends: false }], reply: None });
        for x in [
            "",
            "<actions",
            "<toast><actions/></toast>",
            "<toast><actions><action</actions></toast>",
            r#"<toast><actions><action arguments="a"/></actions></toast>"#,
            r#"<toast><actions><input id="r" type="text"/></actions></toast>"#,
            r#"<toast><actions><action activationType="system" arguments="snooze" content="Later"/></actions></toast>"#,
            // Nobody would see what was chosen.
            r#"<toast><actions><input id="t" type="selection"><selection id="5" content="5 min"/></input><action content="Later" arguments="a"/></actions></toast>"#,
            r#"<toast><actions><input id="a" type="text"/><input id="b" type="text"/><action content="Send" arguments="a"/></actions></toast>"#,
        ] {
            assert_eq!(asks(x), Asks::default(), "{x}");
        }
    }
    #[test]
    fn leaves_the_rest_alone() {
        for x in [
            "",
            "<image",
            "<image >",
            r#"<image src="C:\a.png"/>"#,
            r#"<image placement="appLogoOverride" src="https://example.com/a.png"/>"#,
            r#"<image placement="appLogoOverride" src="ms-appx:///a.png"/>"#,
            r#"<image placement="appLogoOverride" src="\\server\a.png"/>"#,
            r#"<image placement="appLogoOverride" xsrc="C:\a.png"/>"#,
            "<image placement=\"appLogoOverride\" src=\"ą",
        ] {
            assert_eq!(face(x), None, "{x}");
        }
    }
}
