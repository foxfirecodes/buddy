use super::{App, Event, LibraryFilter, artwork::Artwork, offline};
use crate::{
    model::{id, when},
    phase::{
        self, INK as CANVAS, INSET, LINE, MUTED, ORANGE, PANEL as SURFACE, TEXT, body, heading,
        icon, mono,
    },
    setup::{DeviceState, Row},
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};
use std::ops::Range;

const FOOTER: Color32 = Color32::from_rgb(31, 31, 33);
const ART_CORNERS: CornerRadius = CornerRadius {
    nw: 7,
    ne: 7,
    sw: 0,
    se: 0,
};
const FILTERS: [(LibraryFilter, &str, &str, char); 3] = [
    (LibraryFilter::All, "Game library", "All games", '\u{ea28}'),
    (
        LibraryFilter::Configured,
        "Configured",
        "Configured",
        '\u{e627}',
    ),
    (
        LibraryFilter::Server,
        "Server recipes",
        "Server recipes",
        '\u{e2c0}',
    ),
];

fn glyph(symbol: char, size: f32, color: Color32) -> RichText {
    RichText::new(symbol.to_string())
        .font(icon(size))
        .color(color)
}

fn icon_button(symbol: char, size: f32) -> Button<'static> {
    Button::new(glyph(symbol, 20., MUTED)).min_size(vec2(size, size))
}

fn describe(response: egui::Response, label: &str) -> egui::Response {
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, response.enabled(), label));
    response.on_hover_text(label)
}

fn menu(ui: &mut Ui, button: Button<'_>, contents: impl FnOnce(&mut Ui)) -> egui::Response {
    egui::containers::menu::MenuButton::from_button(button)
        .ui(ui, contents)
        .0
}

fn brand(ui: &mut Ui) {
    phase::brand(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.), Sense::hover());
    for (start, end, x, alpha) in [
        (8., 2., 0.35, 255),
        (5., 5., 0.33, 178),
        (2., 8., 0.31, 115),
    ] {
        let y = rect.top();
        let bend = rect.left() + x * rect.width();
        let color = Color32::from_rgba_unmultiplied(242, 101, 34, alpha);
        ui.painter().add(egui::Shape::line(
            vec![
                pos2(rect.left(), y + start),
                pos2(bend, y + start),
                pos2(bend + 10., y + end),
                pos2(rect.right(), y + end),
            ],
            Stroke::new(1.3_f32, color),
        ));
    }
}

fn rail_button(ui: &Ui, label: &str, symbol: char, compact: bool, active: bool) -> Button<'static> {
    let color = if active { CANVAS } else { MUTED };
    let button = if compact {
        Button::new(glyph(symbol, 22., color)).min_size(vec2(48., 48.))
    } else {
        Button::new((glyph(symbol, 17., color), RichText::new(label).color(color)))
            .min_size(vec2(ui.available_width(), 35.))
    };
    if active {
        button.fill(ORANGE)
    } else {
        button.frame_when_inactive(false)
    }
}

impl App {
    pub(super) fn show_workspace(&mut self, ctx: &egui::Context) {
        let width = ctx.screen_rect().width();
        let on_deck = std::env::var("SteamDeck").as_deref() == Ok("1");
        let compact = width < 1120. || on_deck;
        let counts =
            FILTERS.map(|(filter, ..)| self.games.iter().filter(|row| filter.matches(row)).count());
        egui::SidePanel::left("library-rail")
            .exact_width(if compact { 80. } else { 240. })
            .resizable(false)
            .frame(Frame::new().fill(SURFACE).inner_margin(if compact {
                Margin::symmetric(8, 16)
            } else {
                Margin::same(24)
            }))
            .show(ctx, |ui| {
                ui.painter().vline(
                    ui.max_rect().right() + if compact { 8. } else { 24. },
                    ui.max_rect().top() - 24. ..=ui.max_rect().bottom() + 24.,
                    Stroke::new(1_f32, LINE),
                );
                ui.add_enabled_ui(!self.busy, |ui| {
                    if compact {
                        ui.vertical_centered(phase::brand_mark);
                    } else {
                        brand(ui);
                    }
                    ui.add_space(if compact { 14. } else { 22. });
                    ui.spacing_mut().item_spacing.y = if compact { 8. } else { 4. };
                    for (i, (filter, label, _, symbol)) in FILTERS.into_iter().enumerate() {
                        let active = self.devices.is_none() && self.library_filter == filter;
                        let button = rail_button(ui, label, symbol, compact, active);
                        let response = if compact {
                            ui.vertical_centered(|ui| ui.add(button)).inner
                        } else {
                            ui.add(button)
                        };
                        if !compact {
                            let center =
                                pos2(response.rect.right() - 25., response.rect.center().y);
                            if active {
                                ui.painter().rect_filled(
                                    Rect::from_center_size(center, vec2(31., 17.)),
                                    4,
                                    INSET,
                                );
                            }
                            ui.painter().text(
                                center,
                                Align2::CENTER_CENTER,
                                counts[i],
                                mono(11.),
                                if active { TEXT } else { MUTED },
                            );
                        }
                        let accessible = format!("{label} ({})", counts[i]);
                        response.widget_info(|| {
                            WidgetInfo::selected(
                                WidgetType::Button,
                                response.enabled(),
                                active,
                                &accessible,
                            )
                        });
                        if response.on_hover_text(&accessible).clicked() {
                            if self.devices.take().is_some() || !self.selected.is_empty() {
                                self.leave_game();
                            }
                            self.library_filter = filter;
                        }
                    }
                    let devices =
                        rail_button(ui, "Devices", '\u{e326}', compact, self.devices.is_some());
                    let settings = rail_button(ui, "Settings", '\u{e429}', compact, false);
                    let menus = |ui: &mut Ui| {
                        if describe(ui.add(devices), "Devices").clicked() {
                            self.open_devices(None);
                        }
                        describe(menu(ui, settings, |ui| self.settings_menu(ui)), "Settings");
                    };
                    if compact {
                        ui.vertical_centered(menus);
                    } else {
                        menus(ui);
                    }
                });

                if compact {
                    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(48., 42.), Sense::hover());
                        ui.painter().rect(
                            rect,
                            4,
                            INSET,
                            Stroke::new(1_f32, LINE),
                            StrokeKind::Inside,
                        );
                        ui.painter()
                            .circle_filled(rect.center_top() + vec2(0., 12.), 4., ORANGE);
                        let (label, font) = if on_deck {
                            ("DECK", mono(10.))
                        } else {
                            ("\u{e326}", icon(14.))
                        };
                        ui.painter().text(
                            rect.center() + vec2(0., 7.),
                            Align2::CENTER_CENTER,
                            label,
                            font,
                            MUTED,
                        );
                        response.on_hover_text(format!(
                            "{} · {}\n{}",
                            self.device, self.account, self.url
                        ));
                    });
                } else {
                    self.device_dock(ui);
                }
            });

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(CANVAS)
                    .inner_margin(if width < 650. { 12 } else { 24 }),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(!self.busy, |ui| {
                    if self.devices.is_some() {
                        egui::ScrollArea::vertical()
                            .id_salt("devices-page")
                            .show(ui, |ui| self.devices_page(ui));
                    } else if self.selected.is_empty() {
                        self.library_toolbar(ui, compact);
                        ui.add_space(if compact { 16. } else { 24. });
                        self.library_games(ui, compact, counts);
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt(("game-page", &self.selected, self.page))
                            .show(ui, |ui| self.game(ui, compact));
                    }
                });
            });
    }

    fn device_dock(&mut self, ui: &mut Ui) {
        ui.add_space((ui.available_height() - 132.).max(0.));
        Frame::new()
            .fill(INSET)
            .corner_radius(8)
            .stroke(Stroke::new(1_f32, LINE))
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                phase::file_row(
                    ui,
                    |ui| {
                        let (dot, _) = ui.allocate_exact_size(vec2(9., 9.), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.5, ORANGE);
                        ui.add(
                            egui::Label::new(RichText::new(&self.device).font(mono(12.)))
                                .truncate(),
                        )
                        .on_hover_text(&self.device);
                    },
                    |ui| {
                        ui.allocate_ui_with_layout(
                            vec2(60., 20.),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&self.account).font(body(11.)).color(MUTED),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&self.account);
                            },
                        );
                    },
                );
                ui.add(
                    egui::Label::new(RichText::new(&self.url).font(mono(11.)).color(MUTED))
                        .truncate(),
                )
                .on_hover_text(&self.url);
                ui.separator();
                ui.add_enabled_ui(!self.busy, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().button_padding.x = 2.;
                        ui.spacing_mut().interact_size.y = 23.;
                        let action = |label, color| {
                            Button::new(RichText::new(label).font(body(11.)).color(color))
                                .frame_when_inactive(false)
                        };
                        if ui.add(action("Pair device", ORANGE)).clicked() {
                            self.open_devices(Some(super::devices::DeviceSection::Pair));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(action("Approve code", MUTED)).clicked() {
                                self.open_devices(Some(super::devices::DeviceSection::Approve));
                            }
                        });
                    });
                });
            });
    }

    fn library_toolbar(&mut self, ui: &mut Ui, compact: bool) {
        ui.horizontal(|ui| {
            let wide = ui.available_width() > 560.;
            let height = if compact { 42. } else { 38. };
            let reserved = 2. * (height + 8.) + if compact && wide { 120. } else { 0. };
            let search_width =
                (ui.available_width() - reserved).clamp(40., if compact { 384. } else { 448. });
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .font(body(14.))
                    .hint_text(RichText::new("Find a game…").color(MUTED))
                    .margin(Margin {
                        left: 36,
                        right: 10,
                        top: 6,
                        bottom: 6,
                    })
                    .vertical_align(Align::Center)
                    .min_size(vec2(search_width, height))
                    .desired_width(search_width - 46.),
            );
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
                search.request_focus();
            }
            ui.painter().text(
                search.rect.left_center() + vec2(17., 0.),
                Align2::CENTER_CENTER,
                '\u{ef7a}',
                icon(19.),
                MUTED,
            );
            if describe(
                ui.add(icon_button('\u{e5d5}', height)),
                "Refresh game library",
            )
            .clicked()
            {
                self.artwork = Artwork::new();
                self.refresh();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let options = menu(ui, icon_button('\u{e5d3}', height), |ui| {
                    if ui.button("Add non-Steam game…").clicked() {
                        ui.close();
                        self.select(format!("custom-{}", id()), String::new());
                    }
                    if self
                        .games
                        .iter()
                        .any(|row| row.device == DeviceState::Ready)
                        && ui.button("Prepare for offline play…").clicked()
                    {
                        ui.close();
                        self.job(|local| Ok(Event::OfflinePicker(offline::Picker::load(&local)?)));
                    }
                });
                describe(options, "Library options");
                if compact && wide {
                    Frame::new()
                        .fill(INSET)
                        .stroke(Stroke::new(1_f32, LINE))
                        .corner_radius(4)
                        .inner_margin(Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.set_max_width(96.);
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                let (dot, _) = ui.allocate_exact_size(vec2(8., 8.), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 4., ORANGE);
                                ui.add(
                                    egui::Label::new(RichText::new(&self.device).font(mono(12.)))
                                        .truncate(),
                                )
                                .on_hover_text(&self.device);
                            });
                        });
                }
            });
        });
    }

    fn library_games(&mut self, ui: &mut Ui, compact: bool, counts: [usize; 3]) {
        let query = self.filter.trim().to_lowercase();
        let filter = self.library_filter;
        let (configured, discovered): (Vec<_>, Vec<_>) = self
            .games
            .iter()
            .filter(|row| {
                filter.matches(row)
                    && (query.is_empty()
                        || row.title.to_lowercase().contains(&query)
                        || row.id.to_lowercase().contains(&query))
            })
            .partition(|row| row.device == DeviceState::Ready);
        let title_size = if compact { 17. } else { 21. };
        let title = match filter {
            LibraryFilter::All if configured.is_empty() => "Installed & discovered",
            LibraryFilter::All | LibraryFilter::Configured => "Configured on this device",
            LibraryFilter::Server => "Server recipes",
        };
        let result_heading = |ui: &mut Ui| {
            ui.label(RichText::new(title).font(heading(title_size)));
            if filter == LibraryFilter::All && !configured.is_empty() {
                Frame::new()
                    .fill(phase::CONTROL)
                    .stroke(Stroke::new(1_f32, LINE))
                    .corner_radius(4)
                    .inner_margin(Margin::symmetric(7, 2))
                    .show(ui, |ui| {
                        ui.label(RichText::new(configured.len().to_string()).font(mono(11.)));
                    });
            }
        };
        if ui.available_width() >= 655. {
            phase::file_row(ui, result_heading, |ui| {
                filter_tabs(ui, compact, counts, &mut self.library_filter);
            });
        } else {
            ui.horizontal(result_heading);
            filter_tabs(ui, compact, counts, &mut self.library_filter);
        }
        if filter != self.library_filter {
            ui.ctx().request_repaint();
        }
        ui.add_space(if compact { 2. } else { 8. });

        let mut action = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("library-games", &query, filter))
            .show_viewport(ui, |ui, viewport| {
                let viewport = viewport.translate(ui.max_rect().min.to_vec2());
                let width = ui.available_width();
                if !configured.is_empty() {
                    let columns = if width >= 600. { 2 } else { 1 };
                    let height = if compact { 214. } else { 286. };
                    tiled_rows(
                        ui,
                        viewport,
                        configured.len(),
                        columns,
                        height,
                        |ui, index, size| {
                            let row = configured[index];
                            if let Some(choice) =
                                active_card(ui, &mut self.artwork, row, size, compact)
                            {
                                action = Some(choice);
                            }
                        },
                    );
                }
                if configured.is_empty() && discovered.is_empty() && !self.busy {
                    ui.weak(if !query.is_empty() {
                        "No matching games"
                    } else {
                        match filter {
                            LibraryFilter::All => "No games found",
                            LibraryFilter::Configured => "No configured games on this device",
                            LibraryFilter::Server => "No server recipes available",
                        }
                    });
                }
                let show_add = filter == LibraryFilter::All && query.is_empty() && !self.busy;
                let n_tiles = discovered.len() + usize::from(show_add);
                if n_tiles > 0 {
                    if !configured.is_empty() {
                        ui.add_space(if compact { 13. } else { 23. });
                        let title = if filter == LibraryFilter::Server {
                            "Other server recipes"
                        } else {
                            "Installed & discovered"
                        };
                        ui.label(RichText::new(title).font(heading(title_size)));
                        ui.add_space(if compact { 2. } else { 8. });
                    }
                    let columns = if width >= 690. {
                        3
                    } else if width >= 440. {
                        2
                    } else {
                        1
                    };
                    let height = if compact { 72. } else { 185. };
                    tiled_rows(ui, viewport, n_tiles, columns, height, |ui, index, size| {
                        if let Some(row) = discovered.get(index) {
                            if game_tile(ui, &mut self.artwork, row, size, compact).clicked() {
                                action =
                                    Some(LibraryAction::Open(row.id.clone(), row.title.clone()));
                            }
                        } else if add_tile(ui, size, compact).clicked() {
                            action = Some(LibraryAction::Open(
                                format!("custom-{}", id()),
                                String::new(),
                            ));
                        }
                    });
                }
            });
        match action {
            Some(LibraryAction::Open(id, title)) => self.select(id, title),
            Some(LibraryAction::Sync(id)) => {
                self.sync_game(id, self.account_scope.clone(), None, false)
            }
            None => (),
        }
    }
}

fn filter_tabs(ui: &mut Ui, compact: bool, counts: [usize; 3], selected: &mut LibraryFilter) {
    let current = *selected;
    let labels = FILTERS.map(|(_, _, label, _)| label);
    let labels: [String; 3] = std::array::from_fn(|i| format!("{} ({})", labels[i], counts[i]));
    let font = body(12.);
    let text_width: f32 = labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(label.clone(), font.clone(), TEXT)
                .size()
                .x
        })
        .sum();
    let desired_width = text_width + 6. * ui.spacing().button_padding.x + 22.;
    let width = desired_width.min(ui.available_width()).ceil();
    let button_height = if compact { 32. } else { 26. };
    ui.allocate_ui_with_layout(
        vec2(width, button_height + 10.),
        Layout::left_to_right(Align::Center),
        |ui| {
            Frame::new()
                .fill(INSET)
                .stroke(Stroke::new(1_f32, LINE))
                .corner_radius(8)
                .inner_margin(4)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.spacing_mut().interact_size.y = button_height;
                    ui.horizontal_wrapped(|ui| {
                        for ((filter, ..), label) in FILTERS.into_iter().zip(labels) {
                            let active = current == filter;
                            let color = if active { CANVAS } else { MUTED };
                            let button =
                                Button::new(RichText::new(label).font(font.clone()).color(color))
                                    .frame_when_inactive(active)
                                    .selected(active);
                            let button = if active { button.fill(ORANGE) } else { button };
                            if ui.add(button).clicked() {
                                *selected = filter;
                            }
                        }
                    });
                });
        },
    );
}

enum LibraryAction {
    Open(String, String),
    Sync(String),
}

fn tiled_rows(
    ui: &mut Ui,
    viewport: Rect,
    count: usize,
    columns: usize,
    height: f32,
    mut tile: impl FnMut(&mut Ui, usize, Vec2),
) {
    let gap = 16.;
    let pitch = height + gap;
    let top = ui.next_widget_position().y;
    let row_count = count.div_ceil(columns);
    let rows = visible_rows(viewport, top, pitch, row_count);
    let width = ((ui.available_width() - gap * (columns - 1) as f32) / columns as f32).floor();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        ui.set_min_height(row_count as f32 * pitch - gap);
        ui.add_space((rows.start as f32 * pitch).min(row_count as f32 * pitch - gap));
        ui.skip_ahead_auto_ids(rows.start);
        for line in rows {
            ui.horizontal(|ui| {
                for index in line * columns..((line + 1) * columns).min(count) {
                    ui.push_id(index, |ui| tile(ui, index, vec2(width, height)));
                }
            });
        }
    });
}

fn visible_rows(viewport: Rect, top: f32, pitch: f32, count: usize) -> Range<usize> {
    let first = ((viewport.top() - top) / pitch).floor() as usize;
    let last = ((viewport.bottom() - top) / pitch).ceil() as usize;
    first.min(count)..last.min(count)
}

fn paint_text(
    ui: &Ui,
    bounds: Rect,
    align: Align2,
    at: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(bounds.width().max(1.));
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(align.anchor_size(at, galley.size()).min, galley, color);
}

fn thumbnail(
    ui: &Ui,
    art: &mut Artwork,
    rect: Rect,
    row: &Row,
    corners: CornerRadius,
    icon_size: f32,
    hovered: bool,
) {
    let p = ui.painter();
    p.rect_filled(rect, corners, INSET);
    let tint = if hovered {
        Color32::WHITE
    } else {
        Color32::from_gray(216)
    };
    if !art.paint_cover(ui, rect, &row.id, corners, tint) {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            '\u{e161}',
            icon(icon_size),
            MUTED,
        );
    }
}

fn cover(ui: &Ui, art: &mut Artwork, rect: Rect, row: &Row, hovered: bool) {
    thumbnail(ui, art, rect, row, ART_CORNERS, 28., hovered);
    ui.painter()
        .hline(rect.x_range(), rect.bottom(), Stroke::new(1_f32, LINE));
}

fn game_tile(
    ui: &mut Ui,
    art: &mut Artwork,
    row: &Row,
    size: Vec2,
    compact: bool,
) -> egui::Response {
    let status = match row.device {
        DeviceState::Ready => "Configured",
        DeviceState::Paused => "Paused here",
        DeviceState::Pending => "Setup pending",
        DeviceState::NeedsLocations => "Choose locations",
        DeviceState::New if row.mine => "My recipe",
        DeviceState::New if row.shared => "Shared recipe",
        DeviceState::New if row.installed => "Installed",
        DeviceState::New => "Discovered",
    };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            response.enabled(),
            format!("{} · {status}", row.title),
        )
    });
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let focused = response.hovered() || response.has_focus();
        p.rect_filled(rect, 8, SURFACE);
        let (title, state) = if compact {
            let art_rect = Rect::from_min_size(rect.min + vec2(12., 12.), vec2(64., 48.));
            thumbnail(ui, art, art_rect, row, 4.into(), 18., response.hovered());
            let x = art_rect.right() + 12.;
            (pos2(x, rect.top() + 25.), pos2(x + 4., rect.top() + 48.))
        } else {
            let art_rect = Rect::from_min_size(rect.min, vec2(size.x, 112.));
            cover(ui, art, art_rect, row, response.hovered());
            let x = rect.left() + 16.;
            (
                pos2(x, art_rect.bottom() + 24.),
                pos2(x + 4., rect.bottom() - 21.),
            )
        };
        let text_bounds = Rect::from_min_max(title, rect.right_bottom() - vec2(12., 0.));
        paint_text(
            ui,
            text_bounds,
            Align2::LEFT_CENTER,
            title,
            &row.title,
            heading(if compact { 15. } else { 16. }),
            if focused { ORANGE } else { TEXT },
        );
        p.circle_filled(state, 4., if row.installed { ORANGE } else { MUTED });
        p.text(
            state + vec2(10., 0.),
            Align2::LEFT_CENTER,
            status,
            body(12.),
            MUTED,
        );
        p.rect_stroke(
            rect,
            8,
            Stroke::new(1_f32, if focused { ORANGE } else { LINE }),
            StrokeKind::Inside,
        );
    }
    response.on_hover_text(&row.title)
}

fn active_card(
    ui: &mut Ui,
    art: &mut Artwork,
    row: &Row,
    size: Vec2,
    compact: bool,
) -> Option<LibraryAction> {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let p = ui.painter();
    let inset = if compact { 16. } else { 24. };
    let banner = Rect::from_min_size(rect.min, vec2(size.x, if compact { 96. } else { 128. }));
    p.rect_filled(rect, 8, SURFACE);
    cover(ui, art, banner, row, false);

    let status = row.current_save.as_ref().map_or_else(
        || "Configured".to_owned(),
        |save| format!("Saved #{}", save.id),
    );
    let text = p.layout_no_wrap(status, body(11.), ORANGE);
    let badge = Rect::from_min_size(
        banner.right_top() + vec2(-text.size().x - 34., 8.),
        vec2(text.size().x + 26., 23.),
    );
    p.rect(
        badge,
        4,
        INSET,
        Stroke::new(1_f32, LINE),
        StrokeKind::Inside,
    );
    p.circle_filled(badge.left_center() + vec2(11., 0.), 3.5, ORANGE);
    p.galley(
        pos2(badge.left() + 19., badge.center().y - text.size().y * 0.5),
        text,
        ORANGE,
    );

    let locations = format!(
        "{} {}",
        row.locations,
        if row.locations == 1 {
            "location"
        } else {
            "locations"
        }
    );
    let location_text = p.layout_no_wrap(locations, mono(12.), MUTED);
    let y = banner.bottom() + if compact { 22. } else { 33. };
    let title_bounds = Rect::from_min_max(
        rect.min + vec2(inset, 0.),
        rect.max - vec2(inset + location_text.size().x + 10., 0.),
    );
    paint_text(
        ui,
        title_bounds,
        Align2::LEFT_CENTER,
        pos2(title_bounds.left(), y),
        &row.title,
        heading(if compact { 16. } else { 21. }),
        TEXT,
    );
    p.galley(
        pos2(
            rect.right() - inset - location_text.size().x,
            y - location_text.size().y * 0.5,
        ),
        location_text,
        MUTED,
    );

    if let Some(save) = &row.current_save {
        let telemetry = format!("Last save: {}   {}", save.origin, when(save.time));
        paint_text(
            ui,
            rect.shrink2(vec2(inset, 0.)),
            Align2::LEFT_CENTER,
            pos2(rect.left() + inset, y + if compact { 22. } else { 26. }),
            &telemetry,
            mono(12.),
            MUTED,
        );
    }

    let footer = Rect::from_min_max(
        pos2(rect.left(), rect.bottom() - if compact { 53. } else { 66. }),
        rect.max,
    );
    p.rect_filled(
        footer,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 8,
            se: 8,
        },
        FOOTER,
    );
    p.hline(footer.x_range(), footer.top(), Stroke::new(1_f32, LINE));
    p.rect_stroke(rect, 8, Stroke::new(1_f32, LINE), StrokeKind::Inside);
    let mut footer_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("card-actions")
            .max_rect(footer.shrink2(vec2(inset, 0.)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let ui = &mut footer_ui;
    {
        let height = if compact { 34. } else { 36. };
        let open = ui
            .add(Button::new("Open game").min_size(vec2(0., height)))
            .on_hover_text(&row.title);
        let sync = ui
            .with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = Button::new((
                    glyph('\u{e627}', 18., CANVAS),
                    RichText::new("Sync now").color(CANVAS),
                ))
                .fill(ORANGE)
                .min_size(vec2(0., height));
                ui.add(button)
            })
            .inner;
        if open.clicked() {
            Some(LibraryAction::Open(row.id.clone(), row.title.clone()))
        } else if sync.clicked() {
            Some(LibraryAction::Sync(row.id.clone()))
        } else {
            None
        }
    }
}

fn add_tile(ui: &mut Ui, size: Vec2, compact: bool) -> egui::Response {
    let label = "Add non-Steam game";
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, response.enabled(), label));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let focused = response.hovered() || response.has_focus();
        p.rect_filled(rect, 8, INSET);
        let edge = rect.shrink(0.5);
        let path = [
            edge.left_top() + vec2(5., 0.),
            edge.right_top() - vec2(5., 0.),
            edge.right_top() + vec2(0., 5.),
            edge.right_bottom() - vec2(0., 5.),
            edge.right_bottom() - vec2(5., 0.),
            edge.left_bottom() + vec2(5., 0.),
            edge.left_bottom() - vec2(0., 5.),
            edge.left_top() + vec2(0., 5.),
            edge.left_top() + vec2(5., 0.),
        ];
        p.extend(egui::Shape::dashed_line(
            &path,
            Stroke::new(
                1_f32,
                if focused {
                    ORANGE
                } else {
                    Color32::from_rgb(117, 100, 94)
                },
            ),
            4.,
            4.,
        ));
        if compact {
            let text = p.layout_no_wrap(label.into(), body(13.), TEXT);
            let left = rect.center().x - (text.size().x + 28.) * 0.5;
            p.text(
                pos2(left, rect.center().y),
                Align2::LEFT_CENTER,
                '\u{e990}',
                icon(19.),
                ORANGE,
            );
            p.galley(
                pos2(left + 28., rect.center().y - text.size().y * 0.5),
                text,
                TEXT,
            );
        } else {
            p.text(
                rect.center() - vec2(0., 15.),
                Align2::CENTER_CENTER,
                '\u{e990}',
                icon(28.),
                ORANGE,
            );
            p.text(
                rect.center() + vec2(0., 15.),
                Align2::CENTER_CENTER,
                label,
                body(14.),
                TEXT,
            );
        }
    }
    response
}
