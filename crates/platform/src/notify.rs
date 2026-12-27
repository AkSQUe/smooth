//! Notifications that other apps show.
use crate::sqlite::Db;
use crate::Post;
use smooth_core::toast::{asks, face, launch, lines, link, Asks, Face};
use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::path::Path;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::Com::{CoAllowSetForegroundWindow, CoCreateInstance, CLSCTX_LOCAL_SERVER};
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub face: Option<Face>,
    /// Where a click leads, when the notification says so itself.
    pub link: Option<String>,
    /// What to tell the program that sent it about a click, see `click`.
    pub launch: Option<String>,
    /// Its buttons and the field for an answer, as far as somebody hears about them.
    pub asks: Asks,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Windows does not let us read them.
    Denied,
    /// Everything there is, and which of it is new.
    All(Vec<Note>, Vec<u32>),
}
#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Look,
    Remove(u32),
    Clear,
}

/// Read them from the list that Windows itself keeps. The official way to the words of a notification brings
/// some builds of Windows 11 down, along with whoever asked, as soon as there are three of them. It also leaves
/// out the pictures. `None` when the list cannot be read or looks different than expected. `known` are those
/// from the last time.
fn read(ids: &[u32], known: &[Note]) -> Option<Vec<Note>> {
    const ONE: &CStr = c"SELECT n.Payload, h.PrimaryId, n.ArrivalTime FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Id = ?1 ORDER BY n.ArrivalTime DESC LIMIT 1";
    let dir = std::env::var_os("LOCALAPPDATA")?;
    let db = Db::open(&Path::new(&dir).join(r"Microsoft\Windows\Notifications\wpndatabase.db"))?;
    let mut out = vec![];
    for id in ids {
        let Some([xml, sender, at]) = db.rows(ONE, *id as i64)?.pop().and_then(|r| <[String; 3]>::try_from(r).ok()) else { continue };
        let mut lines = lines(&xml);
        let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
        out.push(Note {
            id: *id,
            app: known.iter().find(|n| n.aumid == sender).map_or_else(|| crate::apps::sender_name(&sender), |n| n.app.clone()),
            aumid: sender,
            title,
            body: lines.join("\n"),
            at: at.parse::<i64>().unwrap_or(0) / 10_000_000 - 11_644_473_600,
            face: face(&xml),
            link: link(&xml),
            launch: launch(&xml),
            asks: asks(&xml),
        });
    }
    Some(out)
}
/// The official way, in case the other one stops working.
fn ask(n: &UserNotification) -> Result<Note> {
    // Windows does not say who sent it when the program was not installed as a package.
    let info = n.AppInfo().ok();
    let mut lines = vec![];
    for b in n.Notification()?.Visual()?.Bindings()? {
        for t in b.GetTextElements()? {
            let t = t.Text()?.to_string();
            if !t.trim().is_empty() {
                lines.push(t.trim().to_string());
            }
        }
    }
    let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
    Ok(Note {
        id: n.Id()?,
        app: info.as_ref().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default(),
        aumid: info.and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default(),
        title,
        body: lines.join("\n"),
        at: n.CreationTime()?.UniversalTime / 10_000_000 - 11_644_473_600,
        face: None,
        link: None,
        launch: None,
        asks: Asks::default(),
    })
}

#[interface("53E31837-6600-4A81-9395-75CFFE746F94")]
unsafe trait INotificationActivationCallback: IUnknown {
    fn activate(&self, app: PCWSTR, args: PCWSTR, inputs: *const Input, count: u32) -> HRESULT;
}
/// A field of a notification and what was written there, as Windows hands it over.
#[repr(C)]
struct Input {
    key: PCWSTR,
    value: PCWSTR,
}
/// Who hears about the clicks on the notifications of a program. To find out can take more than a second.
static HEARS: Mutex<Option<HashMap<String, Option<GUID>>>> = Mutex::new(None);
fn known(aumid: &str) -> Option<Option<GUID>> {
    HEARS.lock().unwrap().as_ref()?.get(aumid).copied()
}
fn hears(aumid: &str) -> Option<GUID> {
    known(aumid).unwrap_or_else(|| {
        let class = crate::apps::activator(aumid);
        HEARS.lock().unwrap().get_or_insert_default().insert(aumid.into(), class);
        class
    })
}
/// Tell a program that its notification was clicked, the way Windows does it: a browser then opens the page and a
/// messenger the conversation. False when it does not want to know. Takes a while, so not for the thread of the interface.
pub fn click(aumid: &str, launch: &str) -> bool {
    press(aumid, launch, None, true)
}
/// The same for a button. `reply`: what the program calls the field, and what was written there. `front`: whether it
/// may come forward.
pub fn press(aumid: &str, args: &str, reply: Option<(&str, &str)>, front: bool) -> bool {
    hears(aumid).is_some_and(|class| tell(&class, aumid, args, reply, front))
}
fn tell(class: &GUID, aumid: &str, args: &str, reply: Option<(&str, &str)>, front: bool) -> bool {
    let (aumid, args) = (HSTRING::from(aumid), HSTRING::from(args));
    let words = reply.map(|(k, v)| (HSTRING::from(k), HSTRING::from(v)));
    let inputs: Vec<Input> = words.iter().map(|(k, v)| Input { key: PCWSTR(k.as_ptr()), value: PCWSTR(v.as_ptr()) }).collect();
    let first = if inputs.is_empty() { std::ptr::null() } else { inputs.as_ptr() };
    unsafe {
        let Ok(to) = CoCreateInstance::<_, INotificationActivationCallback>(class, None, CLSCTX_LOCAL_SERVER) else { return false };
        if front {
            // It is about to open a window, which is ours to allow.
            crate::util::earn_foreground();
            crate::wins::let_forward();
            let _ = CoAllowSetForegroundWindow(&*to, None);
        }
        to.activate(PCWSTR(aumid.as_ptr()), PCWSTR(args.as_ptr()), first, inputs.len() as u32).is_ok()
    }
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("notifications", move || {
        let Ok(l) = UserNotificationListener::Current() else { return post(Event::Denied) };
        let allowed = |s: Result<UserNotificationListenerAccessStatus>| s.is_ok_and(|s| s == UserNotificationListenerAccessStatus::Allowed);
        if !allowed(l.GetAccessStatus()) && !allowed(l.RequestAccessAsync().and_then(|a| a.join())) {
            post(Event::Denied);
        }
        let mut last: Vec<Note> = vec![];
        // What there was at the last look, words or not.
        let (mut looked, mut late): (Vec<u32>, u32) = (vec![], 0);
        let mut seen: Option<HashSet<u32>> = None;
        let mut again = false;
        loop {
            // The change event only works for packaged apps, so look every now and then.
            // One look costs well under a millisecond when nothing changed.
            match rx.recv_timeout(Duration::from_millis(if again { 0 } else { 1500 })) {
                Ok(Cmd::Remove(id)) => {
                    let _ = l.RemoveNotification(id);
                }
                Ok(Cmd::Clear) => {
                    let _ = l.ClearNotifications();
                }
                Ok(Cmd::Look) | Err(RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
            again = false;
            if !allowed(l.GetAccessStatus()) {
                continue;
            }
            let Ok(list) = l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join()) else { continue };
            let ids: Vec<u32> = (&list).into_iter().filter_map(|n| n.Id().ok()).collect();
            if seen.is_some() && ids.len() == looked.len() && ids.iter().all(|i| looked.contains(i)) {
                continue;
            }
            let mut now = match read(&ids, &last) {
                Some(v) => v,
                None if late < 5 => {
                    late += 1;
                    continue;
                }
                None => list.into_iter().filter_map(|n| ask(&n).ok()).collect(),
            };
            // One that is not written down yet is there the next time. If it never is, that is that.
            late = if now.len() < ids.len() && late < 5 { late + 1 } else { 0 };
            looked = if late == 0 { ids } else { vec![] };
            now.retain(|n| !n.title.is_empty() || !n.body.is_empty());
            now.sort_by_key(|n| std::cmp::Reverse(n.at));
            // The words come first; buttons follow once it is known whether anybody hears about them.
            let mut unsure = HashSet::new();
            for n in now.iter_mut().filter(|n| n.asks.tells()) {
                let known = known(&n.aumid);
                if known.is_none() {
                    unsure.insert(n.aumid.clone());
                }
                if known.flatten().is_none() {
                    n.asks = std::mem::take(&mut n.asks).unheard();
                }
            }
            let ids: HashSet<u32> = now.iter().map(|n| n.id).collect();
            // What was there before we started is not news.
            let new = seen.as_ref().map_or(vec![], |s| ids.difference(s).copied().collect());
            seen = Some(ids);
            if now != last {
                last = now.clone();
                post(Event::All(now, new));
            }
            for u in &unsure {
                hears(u);
                again = true;
                looked.clear();
            }
        }
    });
    tx
}
