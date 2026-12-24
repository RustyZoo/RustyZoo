//! The overlay for a streaming program (OBS and the like): the page `overlay.html`, and what the
//! game tells it. Such a program only takes an address, so the page has a key in it, which is good
//! for these addresses and nothing else:
//!
//! - `GET /overlay?key=KEY`: the page, with its style and script.
//! - `GET /overlay.css?key=KEY`: `overlay.css` of the user folder, read at each request.
//! - `GET /overlay/events?key=KEY`: server-sent events; `zoo` with the rating and the cash when
//!   they change (`null` without a game), `vote` with the vote that runs and then its result
//!   (`null` after it), `challenge` with the next exhibit the viewers chose (`null` after it), and
//!   `card` for each thing that happens.
//!
//! The names are looked up here, after the pass, and go to the page only. A viewer's id never does,
//! nor a request that waits for the streamer, nor a proposed name before it is drawn.

use super::Sub;
use super::viewers::Given;
use crate::app::{App, Kind, Names};
use crate::mcp::json::Json;

/// The player's own style, in the user folder.
pub(super) const STYLE_FILE: &str = "overlay.css";
const PAGE: &str = include_str!("overlay.html");
/// The header lines of the stylesheet and of the feed.
pub(super) const STYLE: &str = "Content-Type: text/css\r\n\
    X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n";
pub(super) const FEED: &str = "Content-Type: text/event-stream\r\n\
    X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n";

/// The addresses of the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Route {
    Page,
    Style,
    Feed,
}

/// The address of the overlay that `request` (`GET /overlay?key=KEY`) asks for, if it is one, and
/// the key it gives.
pub(super) fn route(request: &str) -> Option<(Route, Option<&str>)> {
    let (path, query) = request.split_once('?').unwrap_or((request, ""));
    let route = match path {
        "GET /overlay" => Route::Page,
        "GET /overlay.css" => Route::Style,
        "GET /overlay/events" => Route::Feed,
        _ => return None,
    };
    let key = query.split('&').find_map(|q| q.strip_prefix("key="));
    Some((route, key))
}

/// The header lines and the text of the page. Only its own script runs, the one with the `nonce`,
/// and it asks nothing of another host. Styles are free: OBS adds the ones of its "Custom CSS" box
/// to the page, with `innerHTML`, so trusted types would break it.
pub(super) fn page(key: &str, nonce: &str) -> (String, Vec<u8>) {
    let head = format!(
        "Content-Type: text/html; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'nonce-{nonce}'; \
         style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src data:; font-src data:; \
         base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n"
    );
    let page = PAGE.replace("{KEY}", key).replace("{NONCE}", nonce);
    (head, page.into_bytes())
}

/// The message with the rating and the cash of the zoo.
pub(crate) fn zoo(app: &App, french: bool) -> String {
    let value = app.standing().map_or(Json::Null, |(rating, cash)| {
        let labels = match french {
            true => ("fr", "Note du zoo", "Argent"),
            false => ("en", "Zoo rating", "Cash"),
        };
        let stat = |label, value| Json::obj([("label", Json::text(label)), ("value", value)]);
        Json::obj([
            ("lang", Json::text(labels.0)),
            ("rating", stat(labels.1, Json::Num(rating.into()))),
            ("cash", stat(labels.2, Json::text(cash))),
        ])
    });
    message("zoo", &value)
}

/// The messages for what happened in the last pass: the events among its log `lines`, and the names
/// `given` to guests and animals of viewers.
pub(crate) fn cards(app: &App, lines: &[String], given: &[Given], french: bool) -> String {
    let happened: Vec<Event> = lines.iter().filter_map(|l| event(l)).collect();
    let names = match happened.is_empty() {
        true => Names::new(),
        false => app.unit_names(),
    };
    let told = happened.iter().filter_map(|event| {
        let animal = |id| Some(names.get(&(Kind::Animal, id))?.clone());
        let say = |en: &str, fr: &str| if french { fr } else { en }.to_string();
        Some(match *event {
            Event::Escape(id) => card(
                "escape",
                animal(id)?,
                say("is on the loose!", "est en liberté !"),
            ),
            Event::Birth(id) => card(
                "birth",
                animal(id)?,
                say("was just born", "vient de naître"),
            ),
            Event::Donation(units) => card(
                "donation",
                app.amount(units),
                say("donated to the zoo", "de don pour le zoo"),
            ),
            Event::End(true) => card(
                "won",
                say("Scenario won", "Scénario réussi"),
                say("Every goal is met", "Tous les objectifs sont atteints"),
            ),
            Event::End(false) => card(
                "lost",
                say("Scenario lost", "Scénario perdu"),
                say("Better luck next time", "Ce sera pour la prochaine fois"),
            ),
        })
    });
    let named = given.iter().map(|g| {
        let (kind, text) = match (g.kind, french) {
            (Kind::Guest, false) => ("guest", "is visiting the zoo".into()),
            (Kind::Guest, true) => ("guest", "visite le zoo".into()),
            (Kind::Animal, false) => ("animal", format!("is the new name of {}", g.own)),
            (Kind::Animal, true) => ("animal", format!("est le nouveau nom de {}", g.own)),
        };
        card(kind, g.name.clone(), text)
    });
    told.chain(named).collect()
}

/// The messages for the viewers who subscribed.
pub(super) fn subs(subs: &[Sub], french: bool) -> String {
    let told = subs.iter().filter_map(|sub| {
        let text = match (sub.kind, french) {
            ("sub", false) => "just subscribed",
            ("sub", true) => "vient de s'abonner",
            ("resub", false) => "subscribed again",
            ("resub", true) => "a renouvelé son abonnement",
            (_, false) => "gifted a subscription",
            (_, true) => "a offert un abonnement",
        };
        Some(card("sub", sub.name.clone()?, text.into()))
    });
    told.collect()
}

/// What a log line tells the overlay.
enum Event {
    Escape(u32),
    Birth(u32),
    Donation(i64),
    /// The scenario ended; whether it was won.
    End(bool),
}

/// The event of the log line `line` (`pass N t=MS ...`), if the overlay shows it.
fn event(line: &str) -> Option<Event> {
    let words: Vec<&str> = line.split(' ').skip(3).collect();
    Some(match words[..] {
        ["animal", "escape", id] => Event::Escape(id.parse().ok()?),
        ["animal", "birth", _, id, ..] => Event::Birth(id.parse().ok()?),
        ["sim", "donation", units] => Event::Donation(units.parse().ok()?),
        ["sim", "scenario", "end", how] => Event::End(how == "won"),
        _ => return None,
    })
}

/// The message of a card: its kind, which names its class, its title and its text.
fn card(kind: &str, title: String, text: String) -> String {
    let value = Json::obj([
        ("kind", Json::text(kind)),
        ("title", Json::text(title)),
        ("text", Json::text(text)),
    ]);
    message("card", &value)
}

/// A server-sent event. The JSON has no line break, which would end the data.
pub(super) fn message(event: &str, value: &Json) -> String {
    format!("event: {event}\ndata: {value}\n\n")
}
