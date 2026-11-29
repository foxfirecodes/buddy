use crate::{
    files::Binding,
    local::{Api, Launcher, Local, default_device, roots},
    model::*,
    options,
    session::{Interface, RunOptions, synchronize},
    setup::{self, DeviceState, Row, Selection},
};
use anyhow::{Result, anyhow, ensure};
use eframe::egui::{self, RichText};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};

mod desktop;
pub(crate) use desktop::{finish_install, list_profiles, steam};
mod dialogs;
pub(crate) use dialogs::{Cancelled, SaveCopy, choose_conflict, choose_with_details};
pub use dialogs::{Progress, choose, decision_window, progress_window};

pub(crate) fn native(size: [f32; 2]) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_icon(crate::phase::app_icon()),
        ..Default::default()
    }
}

pub(crate) fn run_window(
    title: &str,
    size: [f32; 2],
    draw: impl FnMut(&egui::Context) + 'static,
) -> Result<()> {
    struct Window<F>(F);
    impl<F: FnMut(&egui::Context)> eframe::App for Window<F> {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            (self.0)(ctx);
        }
    }
    eframe::run_native(
        title,
        native(size),
        Box::new(move |cc| {
            phase::style(&cc.egui_ctx);
            Ok(Box::new(Window(draw)))
        }),
    )
    .map_err(|e| anyhow!(e.to_string()))
}

use crate::phase;
mod artwork;
mod code_signin;
mod devices;
pub(crate) use code_signin::{approve_terminal, device_login_terminal};
mod game;
mod history;
mod library;
mod offline;
mod onboarding;
mod review;
use onboarding::JoinStep;

struct Detail {
    account_scope: String,
    recipe_revision: i64,
    game: String,
    own: Option<Recipe>,
    retired_slots: std::collections::BTreeSet<String>,
    shared_options: Vec<(String, Recipe)>,
    candidates: Vec<crate::manifest::Suggestion>,
    detected: BTreeMap<PathBuf, Kind>,
    baseline: setup::ReviewBase,
    device: DeviceState,
    has_account_recipe: bool,
    bindings: BTreeMap<String, Binding>,
    named_roots: BTreeMap<String, PathBuf>,
    roots: BTreeMap<String, PathBuf>,
    platform: String,
    cloud_history: bool,
    launcher: Option<Launcher>,
    backups: Vec<Backup>,
    applied_stats: Option<(usize, u64)>,
    offline: bool,
    draft: bool,
    shared: bool,
    retention: u32,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum GamePage {
    Overview,
    Files,
    Backups,
    Settings,
}
enum Event {
    Signed(Credentials),
    Onboarding(JoinStep),
    Catalog(String),
    Bound,
    ReviewStaged(anyhow::Error),
    Games(Vec<Row>),
    Detail(Box<Detail>),
    History(history::History),
    OfflinePicker(offline::Picker),
    Prepared(String, Result<String>),
    Done(String),
    Notice(String),
    DeviceDialog(desktop::DeviceDialog),
    Devices(Vec<(String, String)>),
    PairCommand(String),
    DeviceApproved(String),
    Restarted,
}
type Reply = Result<Event>;
struct App {
    local: Local,
    rx: mpsc::Receiver<Reply>,
    tx: mpsc::Sender<Reply>,
    busy: bool,
    signed: bool,
    account_scope: String,
    offer_steam: bool,
    device_dialog: Option<desktop::DeviceDialog>,
    devices: Option<devices::DevicesPage>,
    join_step: JoinStep,
    url: String,
    account: String,
    password: String,
    device: String,
    invite: String,
    sign_in_method: onboarding::SignInMethod,
    pairing: Option<crate::host::Pairing>,
    private_file: bool,
    games: Vec<Row>,
    filter: String,
    library_filter: LibraryFilter,
    artwork: artwork::Artwork,
    selected: String,
    title: String,
    page: GamePage,
    review: Option<review::Review>,
    launcher: Launcher,
    launcher_args: String,
    detail: Option<Detail>,
    history: Option<history::History>,
    offline_picker: Option<offline::Picker>,
    note: String,
    error: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum LibraryFilter {
    All,
    Configured,
    Server,
}
impl LibraryFilter {
    fn matches(self, row: &Row) -> bool {
        match self {
            Self::All => true,
            Self::Configured => row.device == DeviceState::Ready,
            Self::Server => row.mine || row.shared,
        }
    }
}

fn phase_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).font(phase::heading(28.)));
}

pub(crate) fn error_summary(error: &anyhow::Error) -> String {
    // A caller's context explains which operation failed. Translate bare transport
    // errors only when there is no more specific instruction from that operation.
    let cause: &(dyn std::error::Error + 'static) = error.as_ref();
    if let Some(server) = cause.downcast_ref::<crate::local::ApiError>() {
        return server.1.clone();
    }
    if let Some(http) = cause.downcast_ref::<reqwest::Error>() {
        if crate::local::unreachable(error) {
            return "Couldn’t reach the server. Check the connection and try again.".into();
        }
        if http.is_connect() {
            return "Couldn’t connect. Check the server address and its HTTPS certificate if you use one.".into();
        }
    }
    error.to_string()
}

pub(crate) fn show_problem(ui: &mut egui::Ui, error: &anyhow::Error) {
    let summary = error_summary(error);
    ui.colored_label(ui.visuals().error_fg_color, &summary);
    let details = format!("{error:#}");
    if details != summary {
        ui.collapsing("Details", |ui| ui.monospace(details));
    }
}

impl App {
    fn new(local: Local, offer_steam: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            local,
            tx,
            rx,
            busy: false,
            signed: false,
            account_scope: String::new(),
            offer_steam,
            device_dialog: None,
            devices: None,
            join_step: JoinStep::Opening,
            url: "http://127.0.0.1:7341".into(),
            account: String::new(),
            password: String::new(),
            device: default_device(),
            invite: String::new(),
            sign_in_method: onboarding::SignInMethod::DeviceCode,
            pairing: None,
            private_file: false,
            games: vec![],
            filter: String::new(),
            library_filter: LibraryFilter::All,
            artwork: artwork::Artwork::new(),
            selected: String::new(),
            title: String::new(),
            page: GamePage::Overview,
            review: None,
            launcher: Launcher::default(),
            launcher_args: String::new(),
            detail: None,
            history: None,
            offline_picker: None,
            note: String::new(),
            error: None,
        };
        app.open_profile();
        app
    }
    fn job(&mut self, f: impl FnOnce(Local) -> Result<Event> + Send + 'static) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        self.note.clear();
        let tx = self.tx.clone();
        let local = self.local.clone();
        thread::spawn(move || {
            let _ = tx.send(f(local));
        });
    }
    fn show_error(&mut self, error: anyhow::Error) {
        self.note = error_summary(&error);
        self.error = Some(format!("{error:#}"));
    }
    fn refresh(&mut self) {
        self.job(|l| Ok(Event::Games(setup::games(&l)?)));
    }
    fn load(&mut self) {
        let game = self.selected.clone();
        self.job(move |l| {
            let c = l.credentials()?;
            let s = l.maybe_setup(&c, &game)?;
            let api = Api::new(c.clone())?;
            let (remote, offline) = match api.rpc::<Vec<GameInfo>>(Action::Games) {
                Ok(rows) => (rows.into_iter().find(|r| r.recipe.game == game), false),
                Err(e) if crate::local::unreachable(&e) => (None, true),
                Err(e) => return Err(e),
            };
            let has_account_recipe =
                remote.is_some() || (offline && s.as_ref().is_some_and(|s| s.revision > 0));
            let own_revision = (!offline).then(|| remote.as_ref().map_or(0, |g| g.revision));
            let shared = remote
                .as_ref()
                .map_or_else(|| s.as_ref().is_some_and(|s| s.shared), |r| r.shared);
            let retired_slots = remote
                .as_ref()
                .map(|g| g.retired_slots.clone())
                .or_else(|| s.as_ref().map(|s| s.retired_slots.clone()))
                .unwrap_or_default();
            let own = remote.map(|g| g.recipe).or_else(|| {
                s.as_ref()
                    .filter(|s| !s.recipe.slots.is_empty())
                    .map(|s| s.recipe.clone())
            });
            let retention = own.as_ref().map_or(3, |r| r.retention);
            let shared_options = if own.is_none() && !offline {
                api.rpc::<Vec<GameInfo>>(Action::Catalog)?
                    .into_iter()
                    .filter(|info| info.recipe.game == game)
                    .map(|info| Ok((setup::recipe_hash(&info.recipe)?, info.recipe)))
                    .collect::<Result<Vec<_>>>()?
            } else {
                vec![]
            };
            let named_roots = l.named_roots(&c, &game)?;
            let baseline =
                setup::ReviewBase::new(&l, &c, &game, s.as_ref(), &named_roots, own_revision)?;
            let mut available = roots(&game);
            available.extend(named_roots.clone());
            let (backups, offline) = if has_account_recipe && s.is_some() && !offline {
                match api.rpc(Action::Backups { game: game.clone() }) {
                    Ok(list) => (list, false),
                    Err(e) if crate::local::unreachable(&e) => (vec![], true),
                    Err(e) => return Err(e),
                }
            } else {
                (vec![], offline)
            };
            let device = match s.as_ref() {
                Some(setup)
                    if !setup.bindings.is_empty()
                        && setup
                            .bindings
                            .keys()
                            .all(|name| retired_slots.contains(name))
                        && setup::idle(setup)
                        && setup.draft.is_none() =>
                {
                    DeviceState::Paused
                }
                _ => DeviceState::from_setup(s.as_ref()),
            };
            let mut detail = Detail {
                account_scope: l.scope(&c),
                recipe_revision: own_revision.unwrap_or(0),
                detected: BTreeMap::new(),
                baseline,
                device,
                has_account_recipe,
                platform: setup::runtime(&game),
                bindings: s.as_ref().map(|s| s.bindings.clone()).unwrap_or_default(),
                draft: s.as_ref().is_some_and(|s| s.draft.is_some()),
                shared,
                retention,
                cloud_history: crate::local::has_cloud_history(&game),
                candidates: crate::manifest::candidates(&l, &game)?,
                launcher: l.launcher(&c, &game)?,
                roots: available,
                named_roots,
                game,
                own,
                retired_slots,
                shared_options,
                backups,
                applied_stats: s
                    .as_ref()
                    .and_then(|setup| setup.base.as_ref())
                    .map(|tree| {
                        tree.0
                            .values()
                            .fold((0, 0_u64), |(count, bytes), entry| match entry {
                                Entry::File { size, .. } => {
                                    (count + 1, bytes.saturating_add(*size))
                                }
                                _ => (count, bytes),
                            })
                    }),
                offline,
            };
            detail.detected = review::detected_locations(&detail)?;
            Ok(Event::Detail(Box::new(detail)))
        });
    }
    fn leave_game(&mut self) {
        self.selected.clear();
        self.title.clear();
        self.review = None;
        self.detail = None;
        self.history = None;
        self.note.clear();
        self.error = None;
        self.page = GamePage::Overview;
    }
    fn select(&mut self, game: String, title: String) {
        self.devices = None;
        self.leave_game();
        self.selected = game;
        self.title = title;
        self.load();
    }
    fn finished(&mut self, s: String) {
        if self.selected.is_empty() {
            self.refresh();
        } else {
            self.load();
        }
        self.note = s;
    }
    fn sync(&mut self, restore: Option<i64>, pin: bool) {
        let Some(detail) = &self.detail else { return };
        self.sync_game(
            detail.game.clone(),
            detail.account_scope.clone(),
            restore,
            pin,
        );
    }
    fn sync_game(&mut self, game: String, scope: String, restore: Option<i64>, pin: bool) {
        self.job(move |l| {
            synchronize(
                &l,
                &game,
                RunOptions {
                    restore,
                    pin,
                    expected_scope: Some(scope),
                    ..options()
                },
                Interface::Window,
            )?;
            Ok(Event::Done("Sync complete".into()))
        });
    }
    fn backup_action(&mut self, a: Action) {
        let Some(scope) = self.detail.as_ref().map(|d| d.account_scope.clone()) else {
            return;
        };
        self.job(move |l| {
            let credentials = l.credentials()?;
            ensure!(
                l.scope(&credentials) == scope,
                "account changed; reopen the game"
            );
            if let Action::UnpinCurrent { id, .. } = &a {
                let message = format!(
                    "Keep #{id} as the current save and apply normal retention once it is replaced?"
                );
                ensure!(
                    choose("Remove permanent pin", &message, &["Cancel", "Remove pin"])? == 1,
                    Cancelled
                );
            }
            if let Action::Delete { id, .. } = &a {
                ensure!(
                    choose(
                        "Delete backup",
                        &format!("Delete backup #{id}?"),
                        &["Cancel", "Delete backup"]
                    )? == 1,
                    Cancelled
                );
            }
            Api::new(credentials)?.rpc::<()>(a)?;
            Ok(Event::Done("Backup updated".into()))
        });
    }
}
fn field(ui: &mut egui::Ui, label: &str, text: &mut String) {
    ui.label(label);
    ui.add(phase::input(text));
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.artwork.poll(ctx);
        if let Ok(event) = self.rx.try_recv() {
            self.busy = matches!(&event, Ok(Event::Prepared(..)));
            match event {
                Ok(Event::Signed(credentials)) => {
                    self.remember_profile(&credentials);
                    self.account_scope = self.local.scope(&credentials);
                    self.join_step = JoinStep::Welcome;
                    self.signed = true;
                    self.refresh();
                }
                Ok(Event::Onboarding(step)) => {
                    if let JoinStep::SavedSignIn(record, _) = &step {
                        self.remember_profile(record);
                    }
                    if matches!(self.join_step, JoinStep::Storage { .. })
                        && matches!(step, JoinStep::Storage { .. })
                    {
                        self.note = "The credential store is still unavailable.".into();
                    }
                    self.join_step = step;
                }
                Ok(Event::History(view)) => self.history = Some(view),
                Ok(Event::OfflinePicker(picker)) => self.offline_picker = Some(picker),
                Ok(Event::Prepared(game, result)) => self.prepared_result(game, result),
                Ok(Event::Games(g)) => self.games = g,
                Ok(Event::Catalog(msg)) => {
                    if !self.selected.is_empty() {
                        self.load();
                    }
                    self.note = msg;
                }
                Ok(Event::Detail(d)) => {
                    if d.game == self.selected {
                        let current_save = d.backups.iter().find(|backup| backup.head).cloned();
                        if let Some(row) = self.games.iter_mut().find(|r| r.id == d.game) {
                            row.device = d.device;
                            row.mine = d.has_account_recipe;
                            row.locations = d.bindings.len();
                            row.current_save = current_save;
                        } else if d.device != DeviceState::New {
                            self.games.push(Row {
                                id: d.game.clone(),
                                title: self.title.clone(),
                                installed: false,
                                mine: d.has_account_recipe,
                                device: d.device,
                                shared: false,
                                locations: d.bindings.len(),
                                current_save,
                            });
                            self.games.sort_by_cached_key(|r| r.title.to_lowercase());
                        }
                        if d.draft && self.note == "Setup saved" {
                            self.note = "Setup queued on this device".into();
                        }
                        self.launcher = d.launcher.clone().unwrap_or_default();
                        self.launcher_args = self.launcher.args.join("\n");
                        if d.device.needs_locations() {
                            self.page = GamePage::Files;
                        }
                        self.review = None;
                        self.detail = Some(*d);
                    }
                }
                Ok(Event::Notice(s)) => self.note = s,
                Ok(Event::DeviceDialog(d)) => self.device_dialog = Some(d),
                Ok(Event::Devices(paired)) => {
                    if let Some(devices) = &mut self.devices {
                        devices.paired = Some(paired);
                    }
                }
                Ok(Event::DeviceApproved(device)) => {
                    if let Some(devices) = &mut self.devices {
                        devices.code.clear();
                    }
                    self.note = format!("Approved {device}. Finish signing in on that device.");
                }
                Ok(Event::PairCommand(command)) => {
                    if let Some(devices) = &mut self.devices {
                        devices.command = Some(command);
                    }
                }
                Ok(Event::Restarted) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Ok(Event::Done(s)) => {
                    self.finished(s);
                }
                Ok(Event::ReviewStaged(error)) => {
                    self.page = GamePage::Overview;
                    self.review = None;
                    self.finished(format!(
                        "Setup edits are queued on this device. {}",
                        error_summary(&error)
                    ));
                    self.error = Some(format!("{error:#}"));
                }
                Ok(Event::Bound) => {
                    self.page = GamePage::Overview;
                    self.review = None;
                    self.finished("Setup saved".into());
                }
                Err(e) if e.is::<Cancelled>() => {}
                Err(e) => self.show_error(e),
            }
        }
        if !self.signed {
            self.show_sign_in_bar(ctx);
        }
        if self.busy || !self.note.is_empty() {
            egui::TopBottomPanel::bottom("status")
                .frame(
                    egui::Frame::new()
                        .fill(phase::PANEL)
                        .inner_margin(egui::Margin::symmetric(18, 7)),
                )
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if self.busy {
                            ui.spinner();
                        }
                        let color = if self.error.is_some() {
                            ui.visuals().error_fg_color
                        } else {
                            phase::TEXT
                        };
                        ui.colored_label(color, &self.note);
                    });
                    if let Some(details) = &self.error
                        && details != &self.note
                    {
                        ui.collapsing("Details", |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(100.)
                                .show(ui, |ui| ui.monospace(details));
                        });
                    }
                });
        }
        if self.signed {
            self.show_workspace(ctx);
        } else {
            self.show_sign_in(ctx);
        }
        self.show_device_dialog(ctx);
        self.show_offline_picker(ctx);
        if self.busy {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}
pub fn gui(l: Local) -> Result<()> {
    open_gui(l, false)
}
fn open_gui(l: Local, offer_steam: bool) -> Result<()> {
    eframe::run_native(
        "Buddy",
        native([1280., 800.]),
        Box::new(move |cc| {
            phase::style(&cc.egui_ctx);
            Ok(Box::new(App::new(l, offer_steam)))
        }),
    )
    .map_err(|e| anyhow!(e.to_string()))
}
pub fn tui(l: &Local) -> Result<()> {
    use inquire::{Confirm, Password, Select, Text};
    loop {
        let item = Select::new(
            "Buddy",
            vec![
                "Games",
                "Prepare for offline play",
                "Sign in with a device code",
                "Approve a device",
                "Sign in",
                "Add non-Steam game",
                "Quit",
            ],
        )
        .prompt()?;
        if item == "Quit" {
            return Ok(());
        }
        if item == "Approve a device" {
            let code = Text::new("Code on the device signing in").prompt()?;
            approve_terminal(l, &code)?;
            continue;
        }
        if matches!(item, "Sign in" | "Sign in with a device code") {
            let path = Text::new("Server pairing file (blank to enter a URL)").prompt()?;
            let pairing = (!path.is_empty())
                .then(|| crate::host::Pairing::load(Path::new(&path)))
                .transpose()?;
            let url = if let Some(p) = &pairing {
                println!("{} · {}", p.url, p.fingerprint());
                p.url.clone()
            } else {
                Text::new("Server URL")
                    .with_default("http://127.0.0.1:7341")
                    .prompt()?
            };
            let device = Text::new("Device")
                .with_default(&default_device())
                .prompt()?;
            let private_file = if onboarding::secret_service_absent() {
                if !Confirm::new("Save this device’s token in Buddy’s private app data?")
                    .with_default(false)
                    .prompt()?
                {
                    continue;
                }
                true
            } else {
                Confirm::new("Store token in a private file instead of the OS credential store?")
                    .with_default(false)
                    .prompt()?
            };
            if item == "Sign in with a device code" {
                device_login_terminal(l, &url, pairing.as_ref(), device, private_file)?;
                continue;
            }
            let account = Text::new("Account").prompt()?;
            let password = Password::new("Password").without_confirmation().prompt()?;
            let invite = Text::new("Invite (blank for existing account)").prompt()?;
            l.set_login(
                &Api::login_paired(
                    &url,
                    Login {
                        account,
                        password,
                        device,
                        invite: (!invite.is_empty()).then_some(invite),
                    },
                    pairing.as_ref(),
                )?,
                private_file,
            )?;
            continue;
        }
        if item == "Prepare for offline play" {
            offline::prepare_terminal(l)?;
            continue;
        }
        let (game, title) = if item == "Games" {
            let rows = setup::games(l)?;
            if rows.is_empty() {
                println!("No games found.");
                continue;
            }
            let items = rows
                .iter()
                .map(|r| {
                    format!(
                        "{} ({}){}",
                        r.title,
                        r.id,
                        if r.shared { " · shared" } else { "" }
                    )
                })
                .collect::<Vec<_>>();
            let i = Select::new("Search games", items).raw_prompt()?.index;
            (rows[i].id.clone(), rows[i].title.clone())
        } else {
            (
                format!("custom-{}", id()),
                Text::new("Game title").prompt()?,
            )
        };
        let action = Select::new(
            &title,
            vec![
                "Select files",
                "Sync",
                "Back up now",
                "History",
                "Share and retention",
                "Ignore or include a path",
                "Back",
            ],
        )
        .prompt()?;
        match action {
            "Select files" => {
                let name = Text::new("Slot").with_default("saves").prompt()?;
                let path = PathBuf::from(Text::new("File or directory").prompt()?);
                let kind = if path.is_dir() {
                    Kind::Folder
                } else {
                    Kind::File
                };
                setup::bind(
                    l,
                    Selection {
                        game,
                        title,
                        slot: name,
                        path,
                        kind,
                        settings: false,
                        source: None,
                    },
                    None,
                )?;
            }
            "Sync" | "Back up now" => {
                synchronize(
                    l,
                    &game,
                    RunOptions {
                        pin: action == "Back up now",
                        ..options()
                    },
                    Interface::Terminal,
                )?;
            }
            "Ignore or include a path" => {
                let path = Text::new("Path in recipe (e.g. saves/player/statistics)").prompt()?;
                let action =
                    Select::new("On all devices", vec!["Cancel", "Ignore", "Include again"])
                        .prompt()?;
                if action != "Cancel" {
                    setup::set_ignore(l, &game, &path, action == "Ignore", None)?;
                }
            }
            "Share and retention" => {
                let s = l.setup(&l.credentials()?, &game)?;
                let share = Confirm::new("Publish this file recipe?")
                    .with_default(s.shared)
                    .prompt()?;
                let count = inquire::CustomType::<u32>::new("Previous copies")
                    .with_default(s.recipe.retention)
                    .prompt()?;
                setup::policy(l, &game, Some(count), Some(share))?;
            }
            "History" => {
                let api = Api::new(l.credentials()?)?;
                let list: Vec<Backup> = api.rpc(Action::Backups { game: game.clone() })?;
                if list.is_empty() {
                    println!("No backups yet.");
                    continue;
                }
                let i = Select::new(
                    "Backup",
                    list.iter()
                        .map(|b| format!("#{} {} {} {}", b.id, b.origin, when(b.time), b.reason))
                        .collect(),
                )
                .raw_prompt()?
                .index;
                let id = list[i].id;
                match Select::new(
                    "Action",
                    vec![
                        "Back",
                        "What changed?",
                        "Keep indefinitely",
                        "Restore",
                        "Delete",
                    ],
                )
                .prompt()?
                {
                    "What changed?" => api.backup_changes(&game, id)?.print(),
                    "Keep indefinitely" => api.rpc::<()>(Action::Pin { game, id })?,
                    "Restore" => {
                        synchronize(
                            l,
                            &game,
                            RunOptions {
                                restore: Some(id),
                                ..options()
                            },
                            Interface::Terminal,
                        )?;
                    }
                    "Delete"
                        if Confirm::new("Delete backup?")
                            .with_default(false)
                            .prompt()? =>
                    {
                        api.rpc::<()>(Action::Delete { game, id })?
                    }
                    _ => (),
                }
            }
            _ => (),
        }
    }
}
