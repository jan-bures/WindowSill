use super::*;
use adapters::{http, oauth, todo, weather};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Begin(&'static str, bool),
    SignIn(&'static str, &'static str),
    Views,
    View(String),
    Automatic,
    Forecast,
    Submit,
    Pick(usize),
    PickSummary,
    SelectView(usize),
    Badge(board::BadgeMode),
    Web,
    CheckWeb,
    Toggle(&'static str),
    NoSave,
    Cancel,
}
use Step::*;
fn sign_in_options(provider: &str, category: &str, existing: Option<&Value>) -> Value {
    let mut options = json!({"provider":provider,"category":category,"offline":true});
    if let Some(g) = existing.filter(|g| g["category"] == category) {
        options["account"] = g["account"].clone();
    }
    if matches!(provider, "Mail" | "Calendar") {
        options["titles"] = json!(existing.and_then(|g| g["titles"].as_bool()).unwrap_or(true));
    }
    options
}

#[test]
fn outlook_sign_in_defaults_and_privacy_preference() {
    for provider in ["Mail", "Calendar"] {
        for category in ["Personal", "Work"] {
            assert_eq!(sign_in_options(provider, category, None)["titles"], true);
            for enabled in [false, true] {
                let old = json!({"provider":provider,"category":category,"account":"fixture","titles":enabled});
                let next = sign_in_options(provider, category, Some(&old));
                assert_eq!(next["titles"], enabled);
                assert_eq!(next["account"], "fixture");
            }
        }
    }
    assert!(
        sign_in_options("Spotify", "Personal", None)
            .get("titles")
            .is_none()
    );
}

pub struct Setup {
    id: String,
    provider: &'static str,
    additional: bool,
    pub prompt: Option<&'static str>,
    pub input: TextEdit,
    pub detail: String,
    options: Value,
    cities: Vec<Value>,
    cancel: Arc<AtomicBool>,
    pending: Option<mpsc::Receiver<http::Result<Value>>>,
}
impl Drop for Setup {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release)
    }
}
impl State {
    pub(super) fn step(&mut self, id: &str, step: Step, tx: &mut Tx) {
        if self.live.locked {
            return;
        }
        let Some(tile) = self.prefs.app(id) else {
            return;
        };
        let existing = adapters::options(&self.live.store, &tile.adapter);
        match step {
            Forecast => {
                if self.interactive
                    && !self.private_test
                    && !cfg!(test)
                    && let Some(url) = existing.as_ref().and_then(|g| weather::destination(g).ok())
                {
                    if !http::open(&url) {
                        self.notice = Some("Couldn’t open forecast".into())
                    }
                }
                self.restore(tx);
                return;
            }
            Views => {
                if let Some(v) = self.live.todo_views(tile) {
                    let choices = v
                        .views
                        .iter()
                        .map(|(key, label)| {
                            (
                                format!(
                                    "{}{label}",
                                    if v.subject_id.as_ref() == Some(key) {
                                        "✓  "
                                    } else {
                                        ""
                                    }
                                ),
                                Command::Setup(View(key.clone())),
                            )
                        })
                        .collect();
                    self.menu(Some(id.into()), "View".into(), choices, tx);
                }
                return;
            }
            View(ref key) => {
                if let Some(mut g) = existing
                    && self
                        .live
                        .todo_views(tile)
                        .is_some_and(|v| v.views.iter().any(|(k, _)| k == key))
                {
                    g["view_id"] = json!(key);
                    self.bind_live(id, g, tx);
                }
                self.restore(tx);
                return;
            }
            Automatic => {
                self.bind_live(id,json!({"provider":"ToDo","view_id":"my_day","show_titles":existing.is_some_and(|g|g["show_titles"]==true)}),tx);
                self.restore(tx);
                return;
            }
            Badge(mode) => {
                self.prefs
                    .board
                    .all_apps_mut()
                    .find(|a| a.instance_id == id)
                    .unwrap()
                    .badge_mode = mode;
                self.editor.history.clear();
                self.save();
                self.configure(id, Command::Live, tx);
                tx.instant();
                return;
            }
            NoSave => {
                self.bind_live(id, json!({"provider":"Spotify"}), tx);
                self.restore(tx);
                return;
            }
            Web if existing.as_ref().is_some_and(|g| g["web"] == true) => {
                self.step(id, Toggle("web"), tx);
                return;
            }
            CheckWeb => {
                if let Some(g) = existing
                    && let Ok(url) = adapters::web_destination(&g)
                    && !self.private_test
                    && self.interactive
                    && !cfg!(test)
                {
                    if !http::open(&url) {
                        self.notice = Some("Couldn’t open Outlook on the web".into());
                        self.restore(tx);
                        return;
                    }
                }
                self.step(id, Web, tx);
                return;
            }
            Web => {
                self.menu(
                    Some(id.into()),
                    "Verify the browser account".into(),
                    vec![
                        (
                            "Check destination in browser".into(),
                            Command::Setup(CheckWeb),
                        ),
                        (
                            "I verified the matching web account".into(),
                            Command::Setup(Toggle("web")),
                        ),
                        ("Cancel".into(), Command::Setup(Cancel)),
                    ],
                    tx,
                );
                return;
            }
            Toggle(field) => {
                if let Some(mut g) = existing {
                    g[field] = json!(g[field] != true);
                    self.bind_live(id, g, tx);
                    self.restore(tx);
                }
                return;
            }
            Cancel => {
                self.editor.setup = None;
                self.restore(tx);
                return;
            }
            Begin(provider, _) | SignIn(provider, _) => {
                if !self
                    .app_index(&tile.key)
                    .is_some_and(|i| adapters::supports(&self.apps[i].source, provider))
                {
                    return;
                }
                let additional = matches!(step, Begin(_, true));
                let mut options = json!({"provider":provider});
                if let SignIn(_, category) = step {
                    options = sign_in_options(provider, category, existing.as_ref());
                } else if provider == "Weather" {
                    options["fahrenheit"] =
                        json!(existing.is_some_and(|g| g["fahrenheit"] == true));
                }
                self.editor.setup = Some(Setup {
                    id: id.into(),
                    provider,
                    additional,
                    input: TextEdit::new(""),
                    prompt: None,
                    detail: String::new(),
                    options,
                    cities: vec![],
                    cancel: Arc::new(false.into()),
                    pending: None,
                });
            }
            _ => {}
        }
        let Some(cfg) = self.editor.setup.as_mut().filter(|c| c.id == id) else {
            return;
        };
        match step {
            Begin("ToDo", _) | PickSummary
                if cfg.provider == "ToDo" && self.interactive && !self.private_test =>
            {
                let (send, recv) = mpsc::channel();
                cfg.pending = Some(recv);
                let wake = self.live.wake.clone();
                let cancel = cfg.cancel.clone();
                std::thread::spawn(move || {
                    let result = todo::pick(&cancel)
                        .map(|reply| reply.unwrap_or(Value::Null))
                        .map_err(|_| http::Error::Failed);
                    if send.send(result).is_ok()
                        && let Some(w) = wake
                    {
                        w()
                    }
                });
            }
            SelectView(i) if cfg.provider == "ToDo" => {
                if let Some(grant) = todo::grant(&cfg.options, i) {
                    self.finish_setup(grant, tx);
                }
                return;
            }
            Pick(i) => {
                let Some(city) = cfg.cities.get(i) else {
                    return;
                };
                cfg.options["city"] = city.clone();
                let grant = cfg.options.clone();
                self.finish_setup(grant, tx);
                return;
            }
            SignIn(..) | Submit if cfg.provider != "ToDo" => {
                if let Some(remaining) = self
                    .live
                    .setup_retry
                    .get(cfg.provider)
                    .and_then(|at| at.checked_duration_since(Instant::now()))
                {
                    self.setup_menu(&format!("Retry in {}s", remaining.as_secs() + 1), tx);
                    return;
                }
                let query = cfg.input.text.trim().to_owned();
                if cfg.provider == "Weather" && query.is_empty() {
                    self.setup_menu("Enter a city", tx);
                    return;
                }
                if cfg.pending.is_some() {
                    return;
                }
                let client = self.live.http.clone();
                let cancel = cfg.cancel.clone();
                let options = cfg.options.clone();
                let weather = cfg.provider == "Weather";
                let (send, recv) = mpsc::channel();
                cfg.pending = Some(recv);
                if !weather && (self.private_test || cfg!(test) || !self.interactive) {
                    // Exercise the real waiting card without opening a browser.
                    cfg.pending = None;
                    self.setup_menu("", tx);
                    return;
                }
                let wake = self.live.wake.clone();
                std::thread::spawn(move || {
                    let result = if weather {
                        weather::search(&*client, &query).map(Value::Array)
                    } else {
                        oauth::login(&*client, options, &cancel)
                    };
                    if send.send(result).is_ok()
                        && let Some(w) = wake
                    {
                        w()
                    }
                });
            }
            _ => {}
        }
        self.setup_menu("", tx)
    }
    fn setup_menu(&mut self, message: &str, tx: &mut Tx) {
        let Some(cfg) = &mut self.editor.setup else {
            return;
        };
        let mut choices = vec![];
        let mut add = |label: String, step| choices.push((label, Command::Setup(step)));
        let p = cfg.provider;
        cfg.prompt = None;
        let mut title = match p {
            "Weather" => "Change city",
            "Spotify" => "Sign in with Spotify",
            _ => "Sign in with Microsoft",
        }
        .to_owned();
        if p == "ToDo" {
            title = "To-do or not to do".into();
            if cfg.pending.is_some() {
                cfg.detail = "Choose a local summary export in the Windows file picker.".into();
            } else if let Some(views) = cfg.options["views"].as_array() {
                cfg.detail = "Choose one published view. This tile will show its counts. Task titles stay hidden until you enable them.".into();
                for (i, view) in views.iter().enumerate() {
                    add(
                        format!(
                            "{} · {}",
                            view["label"].as_str().unwrap(),
                            view["id"].as_str().unwrap()
                        ),
                        SelectView(i),
                    );
                }
            } else {
                cfg.detail = "Select a local JSON summary exported by your app.".into();
                add("Choose summary file…".into(), PickSummary);
            }
            add("Cancel".into(), Cancel);
        } else if cfg.pending.is_some() || p != "Weather" && message.is_empty() {
            cfg.detail = if p == "Weather" {
                "Searching Open-Meteo…"
            } else {
                "Complete sign-in in your browser."
            }
            .into();
            add("Cancel".into(), Cancel)
        } else if p == "Weather" {
            if !cfg.cities.is_empty() {
                cfg.detail = "Choose the exact city, region, country and time zone.".into();
                for (i, c) in cfg.cities.iter().enumerate() {
                    add(c["label"].as_str().unwrap_or("").into(), Pick(i))
                }
                add("Search again".into(), Begin("Weather", false));
            } else {
                cfg.detail =
                    "Search sends the city query to Open-Meteo. No automatic location detection."
                        .into();
                cfg.prompt = Some("City");
                add("Search".into(), Submit)
            }
        } else {
            cfg.detail = "You can retry sign-in or cancel.".into();
            let category = if cfg.options["category"] == "Work" {
                "Work"
            } else {
                "Personal"
            };
            add("Try again".into(), SignIn(p, category));
            add("Cancel".into(), Cancel);
        }
        if !message.is_empty() {
            title = message.into()
        }
        let id = cfg.id.clone();
        let input = cfg.prompt.is_some();
        self.menu(Some(id), title, choices, tx);
        if input {
            tx.focus("setup-input", false)
        }
    }
    fn finish_setup(&mut self, grant: Value, tx: &mut Tx) {
        let Some(cfg) = self.editor.setup.as_ref() else {
            return;
        };
        let mut id = cfg.id.clone();
        let more = cfg.additional;
        self.editor.setup = None;
        self.panel = None;
        let previous = self.prefs.board.clone();
        if more {
            let key = self.prefs.app(&id).unwrap().key.clone();
            let Some(new) = self.prefs.board.additional_pin(&key) else {
                self.notice = Some("Couldn’t add tile".into());
                return;
            };
            id = new;
            self.editor.open = None;
        }
        self.bind_live(&id, grant, tx);
        if more
            && self
                .prefs
                .app(&id)
                .is_some_and(|a| a.adapter.parts().is_none())
        {
            self.prefs.board = previous;
        } else {
            self.focus_tile(&id, tx)
        }
    }
    pub fn show_summary_choices(&mut self, selection: Value, tx: &mut Tx) {
        if let Some(cfg) = self.editor.setup.as_mut().filter(|c| c.provider == "ToDo") {
            cfg.options = selection;
            self.setup_menu("", tx);
        }
    }
    pub fn poll_setup(&mut self, tx: &mut Tx) -> bool {
        let Some(cfg) = self.editor.setup.as_mut() else {
            return false;
        };
        if self.panel.as_ref().and_then(|p| p.id.as_ref()) != Some(&cfg.id) {
            self.editor.setup = None;
            return false;
        }
        let Some(rx) = &cfg.pending else { return false };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(http::Error::Failed),
        };
        cfg.pending = None;
        if cfg.provider == "ToDo" {
            match result {
                Ok(Value::Null) => self.dismiss(tx),
                Ok(selection) => self.show_summary_choices(selection, tx),
                Err(_) => self.setup_menu("Summary unavailable · choose a local JSON export", tx),
            }
            return true;
        }
        match result {
            Ok(Value::Array(rows)) => {
                cfg.cities = rows;
                let empty = cfg.cities.is_empty();
                self.setup_menu(if empty { "No matching city" } else { "" }, tx)
            }
            Ok(grant) => self.finish_setup(grant, tx),
            Err(e @ http::Error::Throttle(_)) => {
                let delay = e.delay(0);
                self.live
                    .setup_retry
                    .insert(cfg.provider, Instant::now() + delay);
                self.setup_menu(&format!("Retry in {}s", delay.as_secs()), tx)
            }
            Err(http::Error::Unconfigured) => self.setup_menu(
                "Missing OAuth client ID · add it to %LOCALAPPDATA%\\WindowSill\\oauth.json",
                tx,
            ),
            Err(http::Error::Reauth) => self.setup_menu("Sign-in denied · try again", tx),
            Err(_) => self.setup_menu("Request failed · try again", tx),
        }
        true
    }
}
