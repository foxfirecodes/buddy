use super::{App, Event, desktop::ReleaseAction};
use crate::{device_code, local::Api, model::Action, phase};
use anyhow::ensure;
use eframe::egui::{self, RichText, Stroke, Ui};

const PLATFORMS: [(&str, &str); 2] = [
    ("Linux / Steam Deck", "linux-x86_64"),
    ("Windows", "windows-x86_64"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DeviceSection {
    Approve,
    Pair,
}

#[derive(Default)]
pub(super) struct DevicesPage {
    pub(super) paired: Option<Vec<(String, String)>>,
    pub(super) command: Option<String>,
    pub(super) code: String,
    platform: usize,
    focus: Option<DeviceSection>,
}

impl App {
    pub(super) fn open_devices(&mut self, focus: Option<DeviceSection>) {
        if let Some(devices) = &mut self.devices {
            devices.focus = focus;
        } else {
            self.leave_game();
            self.devices = Some(DevicesPage {
                focus,
                ..Default::default()
            });
            self.refresh_devices();
        }
    }

    fn refresh_devices(&mut self) {
        let scope = self.account_scope.clone();
        self.job(move |local| {
            let credentials = local.credentials()?;
            ensure!(
                scope == local.scope(&credentials),
                "Account changed. Reopen Devices."
            );
            Ok(Event::Devices(Api::new(credentials)?.rpc(Action::Devices)?))
        });
    }

    pub(super) fn devices_page(&mut self, ui: &mut Ui) {
        let Some(devices) = &mut self.devices else {
            return;
        };
        let mut switch = false;
        let mut refresh = false;
        phase::file_row(
            ui,
            |ui| {
                ui.heading("Paired devices");
                if let Some(paired) = &devices.paired {
                    phase::well()
                        .inner_margin(egui::Margin::symmetric(7, 3))
                        .show(ui, |ui| {
                            ui.monospace(paired.len().to_string());
                        });
                }
            },
            |ui| {
                switch = ui.button("Switch account").clicked();
                refresh = ui.add(phase::quiet("Refresh")).clicked();
            },
        );
        ui.add_space(8.);
        if let Some(paired) = &devices.paired {
            let current_is_unique = paired
                .iter()
                .filter(|(_, name)| *name == self.device)
                .count()
                == 1;
            let mut roster: Vec<_> = paired.iter().collect();
            roster.sort_by_key(|(_, name)| !(current_is_unique && *name == self.device));
            for row in roster.chunks(2) {
                phase::split(ui, 0.5, |ui, first| {
                    if let Some((_, name)) = row.get(usize::from(!first)) {
                        device_card(
                            ui,
                            name,
                            (current_is_unique && *name == self.device)
                                .then_some(self.account.as_str()),
                        );
                    }
                });
            }
            if paired.is_empty() {
                ui.weak("No paired devices");
            }
        } else if !self.busy {
            ui.weak("Couldn’t load paired devices");
        }
        ui.add_space(20.);
        let mut review = None;
        let mut pair = None;
        phase::split(ui, 5. / 12., |ui, first| {
            if first {
                review = approval_panel(ui, devices);
            } else {
                pair = pairing_panel(ui, devices);
            }
        });
        if ui.is_enabled() {
            devices.focus = None;
        }
        if switch {
            self.change_account();
        } else if refresh {
            self.refresh_devices();
        } else if let Some(code) = review {
            self.review_device(code);
        } else if let Some(action) = pair {
            match action {
                PairAction::Generate => {
                    let platform = PLATFORMS[devices.platform].1;
                    self.release_action(ReleaseAction::Pair(platform), None);
                }
                PairAction::Copied => {
                    self.note = "Install command copied".into();
                    self.error = None;
                }
            }
        }
    }
}

fn device_card(ui: &mut Ui, name: &str, account: Option<&str>) {
    let color = if account.is_some() {
        phase::ORANGE
    } else {
        phase::MUTED
    };
    phase::panel()
        .stroke(Stroke::new(
            1_f32,
            if account.is_some() {
                phase::ORANGE
            } else {
                phase::LINE
            },
        ))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("\u{e326}")
                        .font(phase::icon(25.))
                        .color(color),
                );
                ui.vertical(|ui| {
                    ui.label(RichText::new(name).font(phase::heading(17.)));
                    ui.weak(match account {
                        Some(account) => format!("This device · {account}"),
                        None => "Paired".into(),
                    });
                });
            });
        });
}

fn approval_panel(ui: &mut Ui, devices: &mut DevicesPage) -> Option<String> {
    phase::panel()
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading("Approve a device");
            ui.weak("Enter the 8-digit code shown on your new device.");
            ui.add_space(6.);
            let field = ui.add(
                phase::input(&mut devices.code)
                    .hint_text("8-digit code")
                    .font(egui::TextStyle::Monospace)
                    .char_limit(12),
            );
            if devices.focus == Some(DeviceSection::Approve) && ui.is_enabled() {
                field.request_focus();
                field.scroll_to_me(None);
            }
            let pad_width = ((ui.available_width() - 16.) / 3.).floor();
            let digits = [
                "1", "2", "3", "4", "5", "6", "7", "8", "9", "Clear", "0", "Delete",
            ];
            for row in digits.chunks(3) {
                ui.horizontal(|ui| {
                    for &label in row {
                        if ui
                            .add_sized([pad_width, 40.], egui::Button::new(label))
                            .clicked()
                        {
                            match label {
                                "Clear" => devices.code.clear(),
                                "Delete" => {
                                    devices.code.pop();
                                }
                                _ if devices.code.chars().filter(char::is_ascii_digit).count()
                                    < 8 =>
                                {
                                    devices.code.push_str(label);
                                }
                                _ => {}
                            }
                        }
                    }
                });
            }
            let code = device_code::normalize(&devices.code);
            let review = phase::full_primary(ui, "Review device", code.is_some());
            if review.clicked()
                || field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                code
            } else {
                None
            }
        })
        .inner
}

enum PairAction {
    Generate,
    Copied,
}

fn pairing_panel(ui: &mut Ui, devices: &mut DevicesPage) -> Option<PairAction> {
    phase::panel()
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading("Pair a new device");
            ui.weak("Run the one-time install command on your new device.");
            ui.add_space(6.);
            let platform = devices.platform;
            let options = egui::ComboBox::from_id_salt("pair-platform")
                .selected_text(PLATFORMS[platform].0)
                .show_ui(ui, |ui| {
                    for (i, (label, _)) in PLATFORMS.iter().enumerate() {
                        ui.selectable_value(&mut devices.platform, i, *label);
                    }
                });
            if devices.focus == Some(DeviceSection::Pair) && ui.is_enabled() {
                options.response.scroll_to_me(None);
            }
            if platform != devices.platform {
                devices.command = None;
            }
            if let Some(command) = &devices.command {
                phase::well().show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("pair-command")
                        .max_height(145.)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut command.as_str())
                                    .frame(false)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                });
                let mut generate = false;
                let mut copied = false;
                phase::file_row(
                    ui,
                    |ui| {
                        generate = ui.add(phase::quiet("Generate another")).clicked();
                    },
                    |ui| {
                        if ui.add(phase::primary("Copy command")).clicked() {
                            ui.ctx().copy_text(command.clone());
                            copied = true;
                        }
                    },
                );
                if copied {
                    Some(PairAction::Copied)
                } else {
                    generate.then_some(PairAction::Generate)
                }
            } else {
                ui.add(phase::primary("Generate install command"))
                    .clicked()
                    .then_some(PairAction::Generate)
            }
        })
        .inner
}
