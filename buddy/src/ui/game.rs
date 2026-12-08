use super::{App, Cancelled, Detail, Event, GamePage, choose, field, history, review};
use crate::{
    local::Local,
    model::{Action, Backup, when},
    phase,
    session::Interface,
    setup::{self, DeviceState},
};
use anyhow::ensure;
use eframe::egui::{self, Align, Button, Frame, Layout, RichText, Stroke, Ui, vec2};
use std::{path::Path, process::Command};

impl App {
    fn apply_launch_action(&mut self, game: &str, action: Option<LaunchAction>) {
        match action {
            Some(LaunchAction::Manage) => self.steam_action(Some(game.to_owned()), None),
            Some(LaunchAction::Copied) => {
                self.note = "Steam launch options copied".into();
                self.error = None;
            }
            None => (),
        }
    }

    pub(super) fn game(&mut self, ui: &mut Ui, compact: bool) {
        if ui.add(phase::quiet("‹  Back to library")).clicked() {
            self.leave_game();
            return;
        }
        let game = self.selected.clone();
        self.game_header(ui, compact);
        ui.add_space(12.);
        let Some(d) = &self.detail else {
            if !self.busy && ui.button("Retry").clicked() {
                self.load();
            }
            return;
        };
        if d.offline {
            ui.weak(if !d.device.needs_locations() {
                "Offline · saved on this device"
            } else {
                "Connect to the server to set up this game"
            });
        }
        if self.page == GamePage::Files && !d.draft {
            if d.device.needs_locations() && game.starts_with("custom-") && d.own.is_none() {
                field(ui, "Game title", &mut self.title);
            }
            let review = self.review.get_or_insert_with(|| {
                let shared = if d.shared_options.len() == 1 {
                    Some(d.shared_options[0].0.clone())
                } else {
                    None
                };
                review::Review::new(d, shared)
            });
            #[cfg(target_os = "linux")]
            let new_proton_game = d.device.needs_locations() && game.starts_with("steam-");
            if let Some(action) = review.show(ui, d, &self.title, &self.local.home) {
                if let review::Action::RemoveSlot(slot) = action {
                    let base = d.baseline.clone();
                    self.job(move |local| {
                        let message = format!("Remove {slot} from the recipe for all devices? Local files stay on disk. Unsaved setup edits will be discarded.");
                        ensure!(choose("Remove from recipe", &message, &["Cancel", "Remove"])? == 1, Cancelled);
                        setup::remove_slot(&local, &base, &slot)?;
                        Ok(Event::Done("Location removed from recipe".into()))
                    });
                    return;
                }
                let review::Action::Save {
                    changes,
                    changed_roots,
                } = action
                else {
                    unreachable!()
                };
                let base = d.baseline.clone();
                let stopping_all = !d.bindings.is_empty()
                    && changes.approved.is_empty()
                    && changes.removed.len() == d.bindings.len();
                let game = game.clone();
                let scope = d.account_scope.clone();
                self.job(move |local| {
                    if !changes.removed.is_empty() {
                        let title = if stopping_all {
                            "Stop syncing this game"
                        } else {
                            "Remove selected locations"
                        };
                        let removed = changes.removed.join(", ");
                        let message = format!(
                            "Stop syncing {removed} on this device? Local files stay on disk."
                        );
                        ensure!(
                            choose(title, &message, &["Cancel", "Save setup"])? == 1,
                            Cancelled
                        );
                    }
                    if !changed_roots.is_empty() {
                        let paths = changed_roots
                            .iter()
                            .map(|path| path.display().to_string())
                            .collect::<Vec<_>>()
                            .join("\n");
                        ensure!(
                            choose(
                                "Approve save locations",
                                &format!("Sync saves to these locations?\n\n{paths}"),
                                &["Cancel", "Approve locations"],
                            )? == 1,
                            Cancelled
                        );
                    }
                    if let Err(error) = setup::save_review(&local, &base, changes) {
                        let credentials = local.credentials()?;
                        if local.scope(&credentials) == scope
                            && local
                                .maybe_setup(&credentials, &game)?
                                .is_some_and(|s| s.draft.is_some())
                        {
                            return Ok(Event::ReviewStaged(error));
                        }
                        return Err(error);
                    }
                    Ok(Event::Bound)
                });
            }
            #[cfg(target_os = "linux")]
            if new_proton_game {
                ui.collapsing("First Play with Proton", |ui| {
                    ui.label("Set up the Steam launch options, then press Play to initialize the prefix.");
                    let action = launch_fields(ui, &self.local, &game);
                    self.apply_launch_action(&game, action);
                });
            }
            return;
        }
        if self.detail.as_ref().is_some_and(|d| d.draft) {
            ui.label("Recipe edits queued on this device");
            ui.horizontal(|ui| {
                if ui.add(phase::primary("Apply edits…")).clicked() {
                    let g = game.clone();
                    self.job(move |l| {
                        setup::review(&l, &g, Interface::Window, false)?;
                        Ok(Event::Done("Recipe edits applied".into()))
                    });
                }
                if ui.add(phase::quiet("Discard edits…")).clicked() {
                    let g = game.clone();
                    self.job(move |l| {
                        ensure!(
                            choose(
                                "Discard recipe edits",
                                "Remove the pending edits on this device?",
                                &["Cancel", "Discard edits"]
                            )? == 1,
                            Cancelled
                        );
                        setup::review(&l, &g, Interface::Window, true)?;
                        Ok(Event::Done("Recipe edits discarded".into()))
                    });
                }
            });
        }
        match self.page {
            GamePage::Files => {}
            GamePage::Backups => self.backups(ui, &game),
            GamePage::Settings => self.game_settings(ui, &game),
            GamePage::Overview => self.overview(ui, &game),
        }
    }
    fn game_header(&mut self, ui: &mut Ui, compact: bool) {
        let d = self.detail.as_ref();
        let title = if self.title.is_empty() {
            "New game"
        } else {
            &self.title
        };
        phase::panel().inner_margin(0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let width = ui.available_width();
            let (banner, _) = ui.allocate_exact_size(
                vec2(width, if compact { 120. } else { 152. }),
                egui::Sense::hover(),
            );
            self.artwork.paint(ui, banner, &self.selected);
            let mut banner_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("game-identity")
                    .max_rect(banner.shrink2(vec2(20., 14.)))
                    .layout(Layout::bottom_up(Align::Min)),
            );
            banner_ui.horizontal_wrapped(|ui| {
                let count = d.map_or(0, |d| live_bindings(d).count());
                if let Some(app) = self.selected.strip_prefix("steam-") {
                    ui.label(RichText::new(format!("Steam · App ID {app}")).font(phase::mono(12.)));
                } else {
                    ui.label(RichText::new("Non-Steam").font(phase::mono(12.)));
                }
                if count > 0 {
                    ui.label(
                        RichText::new(format!(
                            "{count} synced {}",
                            if count == 1 { "location" } else { "locations" }
                        ))
                        .font(phase::mono(12.)),
                    );
                }
            });
            banner_ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(RichText::new(title).font(phase::heading(if compact {
                        25.
                    } else {
                        30.
                    })))
                    .truncate(),
                )
                .on_hover_text(title);
                if let Some(d) = d {
                    if let Some(head) = d.backups.iter().find(|backup| backup.head) {
                        badge(ui, &format!("Snapshot #{}", head.id));
                    } else if d.device == DeviceState::Ready {
                        badge(ui, "Configured");
                    }
                }
            });
            if d.is_some_and(|d| !d.device.needs_locations()) {
                Frame::new()
                    .fill(phase::INSET)
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            for (page, label) in [
                                (GamePage::Overview, "Overview"),
                                (GamePage::Files, "Edit files"),
                                (GamePage::Backups, "Backups"),
                                (GamePage::Settings, "Settings"),
                            ] {
                                if ui.add(phase::tab(label, self.page == page)).clicked()
                                    && self.page != page
                                {
                                    self.page = page;
                                    self.review = None;
                                }
                            }
                        });
                    });
            }
        });
    }

    fn overview(&mut self, ui: &mut Ui, game: &str) {
        let Some(d) = &self.detail else { return };
        let mut sync = false;
        let mut play = false;
        let mut edit = false;
        let mut launch = None;
        phase::split(ui, 7. / 12., |ui, first| {
            if first {
                phase::panel().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let details = |ui: &mut Ui| {
                        ui.vertical(|ui| {
                            ui.colored_label(phase::ORANGE, "Current cloud save");
                            if let Some(current) = d.backups.iter().find(|b| b.head) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&current.origin).font(phase::heading(28.)),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&current.origin);
                                ui.monospace(when(current.time));
                            } else {
                                ui.label(
                                    RichText::new(if d.offline {
                                        "Offline"
                                    } else {
                                        "No saves yet"
                                    })
                                    .font(phase::heading(24.)),
                                );
                            }
                        });
                    };
                    let mut actions = |ui: &mut Ui| {
                        if d.launcher.is_some() {
                            play = ui.button("Play").clicked();
                        }
                        sync = ui
                            .add_enabled(!d.bindings.is_empty(), phase::primary("Sync now"))
                            .clicked();
                    };
                    if ui.available_width() >= 310. {
                        phase::file_row(ui, details, actions);
                    } else {
                        details(ui);
                        ui.horizontal_wrapped(&mut actions);
                    }
                    ui.separator();
                    if let Some((files, size)) = d.applied_stats {
                        let metrics = [
                            ("Applied files", review::file_count(files)),
                            ("Applied payload", review::bytes(size)),
                            ("Rolling history", format!("{} kept", d.retention)),
                        ];
                        if ui.available_width() >= 355. {
                            ui.columns(3, |cols| {
                                for (col, (label, value)) in cols.iter_mut().zip(metrics) {
                                    metric(col, label, value);
                                }
                            });
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                for (label, value) in metrics {
                                    metric(ui, label, value);
                                }
                            });
                        }
                    } else {
                        metric(ui, "Rolling history", format!("{} kept", d.retention));
                    }
                });
                ui.add_space(8.);
                phase::panel().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    phase::file_row(
                        ui,
                        |ui| {
                            ui.heading("Synced locations");
                        },
                        |ui| {
                            edit = ui.add(phase::quiet("Edit files")).clicked();
                        },
                    );
                    if live_bindings(d).next().is_none() {
                        ui.weak("No locations enabled on this device");
                    }
                    for (name, binding) in live_bindings(d) {
                        phase::well().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.strong(name);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(binding.path.display().to_string())
                                        .monospace()
                                        .color(phase::MUTED),
                                )
                                .wrap(),
                            );
                        });
                    }
                });
            } else {
                phase::panel().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if game.starts_with("steam-") {
                        ui.heading("Steam launch wrapper");
                        launch = launch_fields(ui, &self.local, game);
                    } else {
                        ui.collapsing("Steam shortcut", |ui| {
                            launch = launch_fields(ui, &self.local, game);
                        });
                    }
                });
                if !d.backups.is_empty() {
                    ui.add_space(8.);
                    device_activity(ui, &d.backups);
                }
            }
        });
        self.apply_launch_action(game, launch);
        if sync {
            self.sync(None, false);
        } else if play {
            self.play_game(game);
        } else if edit {
            self.page = GamePage::Files;
            self.review = None;
        }
    }

    fn backups(&mut self, ui: &mut Ui, game: &str) {
        let Some(d) = &self.detail else { return };
        let (offline, can_backup, retention) =
            (d.offline, !d.offline && !d.bindings.is_empty(), d.retention);
        let mut back_up = false;
        phase::file_row(
            ui,
            |ui| {
                ui.heading("Save snapshots");
            },
            |ui| {
                back_up = ui
                    .add_enabled(can_backup, phase::primary("Back up now"))
                    .clicked();
            },
        );
        if back_up {
            self.sync(None, true);
        }
        if offline {
            ui.weak("Connect to view backups");
            return;
        }
        let list = self
            .detail
            .as_ref()
            .map(|d| d.backups.clone())
            .unwrap_or_default();
        if list.is_empty() {
            ui.weak("No backups yet");
            return;
        }
        for (title, current, permanent) in [
            ("Current save".to_owned(), true, false),
            (format!("Rolling history ({retention} kept)"), false, false),
            ("Permanent".to_owned(), false, true),
        ] {
            let mut rows = list
                .iter()
                .filter(|b| b.head == current && (current || !b.reason.is_empty() == permanent))
                .peekable();
            if rows.peek().is_none() && !permanent {
                continue;
            }
            ui.add_space(8.);
            let panel = phase::panel().inner_margin(16);
            let panel = if current {
                panel.stroke(Stroke::new(1_f32, phase::ORANGE))
            } else {
                panel
            };
            panel.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(title)
                        .font(phase::heading(16.))
                        .color(if current { phase::ORANGE } else { phase::MUTED }),
                );
                if rows.peek().is_none() {
                    ui.weak("No permanent backups yet");
                }
                for (index, b) in rows.enumerate() {
                    if index != 0 {
                        ui.separator();
                    }
                    ui.push_id(b.id, |ui| self.backup_row(ui, game, b));
                    if let Some(h) = self.history.as_ref().filter(|h| h.matches(game, b.id))
                        && let Some(d) = self.detail.as_ref()
                        && let Some(recipe) = d.own.as_ref()
                        && let Some((path, folder)) = h.show(ui, recipe)
                    {
                        let (game, account, rev) =
                            (game.to_owned(), d.account_scope.clone(), d.recipe_revision);
                        let backup = b.id;
                        self.job(move |local| {
                            history::confirm_ignore(
                                &local, &account, &game, backup, &path, folder,
                            )?;
                            setup::set_ignore(&local, &game, &path, true, Some((&account, rev)))?;
                            Ok(Event::Done("Recipe updated".into()))
                        });
                    }
                }
            });
        }
    }

    fn backup_row(&mut self, ui: &mut Ui, game: &str, b: &Backup) {
        let metadata = |ui: &mut Ui| {
            ui.label(
                RichText::new(format!("#{}", b.id))
                    .font(phase::mono(16.))
                    .color(if b.head { phase::ORANGE } else { phase::TEXT }),
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                ui.label(RichText::new(&b.origin).font(phase::heading(15.)));
                let detail = if b.reason.is_empty() {
                    when(b.time)
                } else {
                    format!("{} · {}", when(b.time), b.reason)
                };
                ui.label(
                    RichText::new(detail)
                        .font(phase::mono(12.))
                        .color(phase::MUTED),
                );
            });
        };
        if ui.available_width() >= 455. {
            let label_width = ui
                .painter()
                .layout_no_wrap(
                    "What changed?".into(),
                    egui::TextStyle::Button.resolve(ui.style()),
                    phase::TEXT,
                )
                .size()
                .x;
            let controls_width = label_width.ceil()
                + 2. * ui.spacing().button_padding.x
                + 44.
                + ui.spacing().item_spacing.x;
            phase::file_row(ui, metadata, |ui| {
                ui.allocate_ui_with_layout(
                    vec2(controls_width, 34.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        self.backup_controls(ui, game, b);
                    },
                );
            });
        } else {
            ui.horizontal_wrapped(metadata);
            ui.horizontal_wrapped(|ui| self.backup_controls(ui, game, b));
        }
    }

    fn backup_controls(&mut self, ui: &mut egui::Ui, game: &str, b: &Backup) {
        let inspecting = self.history.as_ref().is_some_and(|h| h.matches(game, b.id));
        if ui
            .add(Button::new("What changed?").selected(inspecting))
            .clicked()
        {
            if inspecting {
                self.history = None;
            } else if let Some(d) = &self.detail {
                let (account, game, id) = (d.account_scope.clone(), game.to_owned(), b.id);
                self.job(move |local| {
                    Ok(Event::History(history::History::load(
                        &local, &account, game, id,
                    )?))
                });
            }
        }
        phase::overflow_menu(ui, &format!("Options for backup #{}", b.id), |ui| {
            if !b.head && ui.button("Restore…").clicked() {
                ui.close();
                self.sync(Some(b.id), false);
            }
            if b.reason.is_empty() && ui.button("Keep").clicked() {
                ui.close();
                self.backup_action(Action::Pin {
                    game: game.to_owned(),
                    id: b.id,
                });
            }
            if !b.head {
                ui.separator();
                if ui.button("Delete…").clicked() {
                    ui.close();
                    self.backup_action(Action::Delete {
                        game: game.to_owned(),
                        id: b.id,
                    });
                }
            } else if !b.reason.is_empty() && ui.button("Remove pin…").clicked() {
                ui.close();
                self.backup_action(Action::UnpinCurrent {
                    game: game.to_owned(),
                    id: b.id,
                });
            }
        });
    }
    fn game_settings(&mut self, ui: &mut Ui, game: &str) {
        phase::split(ui, 0.5, |ui, policy| {
            if policy {
                phase::panel().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.heading("File recipe & policy");
                    ui.add_space(6.);
                    if let Some(d) = &mut self.detail {
                        ui.checkbox(&mut d.shared, "Publish this file recipe to other accounts");
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Previous versions to keep");
                            ui.add(egui::DragValue::new(&mut d.retention).range(0..=1000));
                        });
                        let (r, s) = (d.retention, d.shared);
                        ui.add_space(8.);
                        if ui.add(phase::primary("Save policy")).clicked() {
                            let game = game.to_owned();
                            self.job(move |local| {
                                setup::policy(&local, &game, Some(r), Some(s))?;
                                Ok(Event::Done("Policy saved".into()))
                            });
                        }
                    }
                });
            } else {
                self.launcher_settings(ui, game);
            }
        });
    }

    fn launcher_settings(&mut self, ui: &mut Ui, game: &str) {
        phase::panel().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading("Launch a game directly");
            ui.add_space(6.);
            if path_field(ui, "Executable", &self.launcher.executable, "Choose…")
                && let Some(path) = rfd::FileDialog::new().pick_file()
            {
                self.launcher.directory = path.parent().unwrap_or(Path::new(".")).to_path_buf();
                self.launcher.executable = path;
            }
            if path_field(ui, "Working directory", &self.launcher.directory, "Browse…")
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                self.launcher.directory = path;
            }
            ui.label("Arguments, one per line");
            ui.add(
                egui::TextEdit::multiline(&mut self.launcher_args)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3)
                    .margin(egui::Margin::same(8)),
            );
            ui.checkbox(
                &mut self.launcher.manual_exit,
                "Ask me when the game has closed",
            );
            let configured = !self.launcher.executable.as_os_str().is_empty();
            let saved = self.detail.as_ref().and_then(|d| d.launcher.as_ref());
            let can_launch = configured
                && saved.is_some_and(|saved| {
                    saved.executable == self.launcher.executable
                        && saved.directory == self.launcher.directory
                        && saved.manual_exit == self.launcher.manual_exit
                        && self
                            .launcher_args
                            .lines()
                            .eq(saved.args.iter().map(String::as_str))
                });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(configured && !can_launch, Button::new("Save launcher"))
                    .clicked()
                {
                    let (g, mut command) = (game.to_owned(), self.launcher.clone());
                    command.args = self.launcher_args.lines().map(str::to_owned).collect();
                    self.job(move |l| {
                        l.save_launcher(&g, command)?;
                        Ok(Event::Done("Local launcher saved".into()))
                    });
                }
                if ui
                    .add_enabled(can_launch, phase::primary("Launch wrapped"))
                    .on_disabled_hover_text("Save the launcher first")
                    .clicked()
                {
                    self.play_game(game);
                }
            });
        });
    }

    fn play_game(&mut self, game: &str) {
        let selected = game.to_owned();
        let scope = self.account_scope.clone();
        self.job(move |local| {
            let credentials = local.credentials()?;
            ensure!(
                local.scope(&credentials) == scope,
                "Account changed. Reopen the game."
            );
            let status = Command::new(std::env::current_exe()?)
                .env("BUDDY_HOME", &local.home)
                .args(["play", &selected])
                .status()?;
            Ok(Event::Done(format!("Game closed ({status})")))
        });
    }
}

fn live_bindings(d: &Detail) -> impl Iterator<Item = (&String, &crate::files::Binding)> {
    d.bindings
        .iter()
        .filter(|(name, _)| !d.retired_slots.contains(*name))
}

fn badge(ui: &mut Ui, label: &str) {
    phase::well()
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.colored_label(phase::ORANGE, label);
        });
}

fn metric(ui: &mut Ui, label: &str, value: String) {
    let column = ui.layout().is_vertical();
    phase::well().show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_min_width(if column { ui.available_width() } else { 100. });
            ui.weak(label);
            ui.monospace(value);
        });
    });
}

fn device_activity(ui: &mut Ui, backups: &[Backup]) {
    phase::panel().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.heading("Device activity");
        let mut shown = std::collections::BTreeSet::new();
        for backup in backups.iter().filter(|b| b.head).chain(backups) {
            if shown.insert(&backup.origin) {
                phase::well().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new(&backup.origin).font(phase::heading(15.)));
                    if backup.head {
                        ui.colored_label(phase::ORANGE, "Current save source");
                    }
                    ui.label(
                        RichText::new(when(backup.time))
                            .font(phase::mono(12.))
                            .color(phase::MUTED),
                    );
                });
            }
        }
    });
}

fn command_well(ui: &mut Ui, mut command: &str) {
    phase::well().show(ui, |ui| {
        ui.add(
            egui::TextEdit::multiline(&mut command)
                .frame(false)
                .font(egui::TextStyle::Monospace)
                .desired_width(f32::INFINITY)
                .desired_rows(1),
        );
    });
}

enum LaunchAction {
    Manage,
    Copied,
}

fn launch_fields(ui: &mut Ui, local: &Local, game: &str) -> Option<LaunchAction> {
    let fields = std::env::current_exe()
        .map_err(anyhow::Error::from)
        .and_then(|exe| {
            crate::steam_launch::LaunchFields::new(
                &exe,
                local.explicit_home.then_some(local.home.as_path()),
                game,
            )
        });
    let mut action = None;
    match fields {
        Ok(f) if f.store_title => {
            command_well(ui, &f.options);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Copy launch options").clicked() {
                    ui.ctx().copy_text(f.options);
                    action = Some(LaunchAction::Copied);
                }
                if ui.button("Manage in Steam…").clicked() {
                    action = Some(LaunchAction::Manage);
                }
            });
        }
        Ok(f) => {
            if ui.button("Manage in Steam…").clicked() {
                action = Some(LaunchAction::Manage);
            }
            ui.collapsing("Launch as a non-Steam shortcut", |ui| {
                ui.label("Save the original Target, Launch Options and Start In directory.");
                if ui.button("Copy new Target").clicked() {
                    ui.ctx().copy_text(f.target);
                }
                if ui.button("Copy Launch Options prefix").clicked() {
                    ui.ctx().copy_text(f.options);
                }
                ui.label("After the prefix, paste the original Target in quotes, followed by its original arguments.");
            });
        }
        Err(e) => {
            ui.label(format!("Unable to format Steam launch options: {e}"));
        }
    }
    action
}

fn path_field(ui: &mut Ui, label: &str, path: &Path, action: &str) -> bool {
    ui.label(label);
    let mut choose = false;
    phase::file_row(
        ui,
        |ui| {
            phase::well()
                .inner_margin(egui::Margin::symmetric(8, 7))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let text = if path.as_os_str().is_empty() {
                        "—".into()
                    } else {
                        path.display().to_string()
                    };
                    ui.add(egui::Label::new(RichText::new(&text).monospace()).truncate())
                        .on_hover_text(text);
                });
        },
        |ui| {
            choose = ui.button(action).clicked();
        },
    );
    choose
}
