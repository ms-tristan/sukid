//! The content drawer: everything that can be placed, as a grid of cards of one size.

use bevy_egui::egui::{self, Color32, CornerRadius, FontId, Sense, Stroke, StrokeKind};
use sukid_client::scene::{Subject, Thumbnails};
use sukid_shared::pack::AssetKind;
use sukid_shared::terrain::Surface;

use super::{Editor, Panels, icons, theme, widgets};
use crate::brush::Mode as BrushMode;
use crate::catalog::{Category, Entry, Gesture};
use crate::state::{Tool, Turn};

/// How wide a card is at least, and how tall it is, in points.
const CARD_WIDTH: f32 = 86.0;
const CARD_HEIGHT: f32 = 92.0;
/// The room for the picture, at the top of a card, and for the name, below it.
const PICTURE: f32 = 58.0;
const GAP: f32 = 6.0;

/// The pictures of props and creatures, if the studio made them.
#[derive(Clone, Copy)]
pub struct Pictures<'a> {
    pub thumbnails: &'a Thumbnails,
    pub texture: egui::TextureId,
}

impl Pictures<'_> {
    /// Where the picture of an entry is in the image, from 0 to 1.
    fn uv(&self, entry: Entry) -> Option<egui::Rect> {
        let subject = match entry {
            Entry::Prop(kind) => Subject::Prop(kind),
            Entry::Creature(kind) => Subject::Creature(kind),
            _ => return None,
        };
        let rect = self.thumbnails.rect(subject)?;
        let size = self.thumbnails.image_size();
        Some(egui::Rect::from_min_max(
            egui::pos2(rect.min.x / size.x, rect.min.y / size.y),
            egui::pos2(rect.max.x / size.x, rect.max.y / size.y),
        ))
    }
}

pub fn show(
    root: &mut egui::Ui,
    panels: &mut Panels,
    editor: &mut Editor<'_>,
    pictures: Option<Pictures<'_>>,
) {
    egui::Panel::left("drawer")
        .default_size(300.0)
        .size_range(220.0..=520.0)
        .show(root, |ui| {
            ui.add_space(4.0);
            ui.heading("Content drawer");
            ui.add(
                egui::TextEdit::singleline(&mut panels.search)
                    .hint_text("Search...")
                    .desired_width(f32::INFINITY),
            );
            tabs(ui, panels);
            ui.separator();
            let search = panels.search.to_lowercase();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for category in Category::ALL {
                        if panels.category.is_some_and(|only| only != category) {
                            continue;
                        }
                        let mut all = Entry::all();
                        all.extend(imported_entries(editor.document));
                        let entries: Vec<Entry> = all
                            .into_iter()
                            .filter(|entry| entry.category() == category)
                            .filter(|&entry| {
                                label(editor.document, entry)
                                    .to_lowercase()
                                    .contains(&search)
                            })
                            .collect();
                        if entries.is_empty() && category != Category::Imported {
                            continue;
                        }
                        widgets::section(ui, category.label(), |ui| {
                            if category == Category::Imported && entries.is_empty() {
                                widgets::hint(
                                    ui,
                                    "Nothing yet: File > Import asset... brings in a .glb model or a .png texture.",
                                );
                            }
                            grid(ui, &entries, editor, pictures);
                        });
                    }
                });
        });
}

/// The cards of what the map brings: one for each of its models and textures.
fn imported_entries(document: &crate::document::Document) -> Vec<Entry> {
    let numbered =
        |kind| (0..document.assets_of(kind).count()).filter_map(|n| u8::try_from(n).ok());
    numbered(AssetKind::Model)
        .map(Entry::Model)
        .chain(numbered(AssetKind::Texture).map(Entry::Texture))
        .collect()
}

/// What a card says: the name of the file, for what the map brings.
fn label(document: &crate::document::Document, entry: Entry) -> String {
    let named = |kind, n: u8| {
        document
            .nth_asset(kind, usize::from(n))
            .map(|asset| asset.name.clone())
    };
    match entry {
        Entry::Model(n) => named(AssetKind::Model, n),
        Entry::Texture(n) => named(AssetKind::Texture, n),
        _ => None,
    }
    .unwrap_or_else(|| entry.label())
}

/// The tabs: all, or one category.
fn tabs(ui: &mut egui::Ui, panels: &mut Panels) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .selectable_label(panels.category.is_none(), "All")
            .clicked()
        {
            panels.category = None;
        }
        for category in Category::ALL {
            if ui
                .selectable_label(panels.category == Some(category), category.label())
                .clicked()
            {
                panels.category = Some(category);
            }
        }
    });
}

/// The cards, as many to a row as fit, all the same size.
fn grid(
    ui: &mut egui::Ui,
    entries: &[Entry],
    editor: &mut Editor<'_>,
    pictures: Option<Pictures<'_>>,
) {
    let available = ui.available_width();
    let columns = (((available + GAP) / (CARD_WIDTH + GAP)).floor() as usize).max(1);
    let width = (available - GAP * (columns - 1) as f32) / columns as f32;
    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
    for row in entries.chunks(columns) {
        ui.horizontal(|ui| {
            for &entry in row {
                card(ui, entry, width, editor, pictures);
            }
        });
    }
}

/// One card: its picture, its name, and what it does when clicked.
fn card(
    ui: &mut egui::Ui,
    entry: Entry,
    width: f32,
    editor: &mut Editor<'_>,
    pictures: Option<Pictures<'_>>,
) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, CARD_HEIGHT), Sense::click());
    let [r, g, b] = entry.color();
    let tint = Color32::from_rgb(r, g, b);
    let armed = *editor.tool == Tool::Place(entry);
    let present = entry
        .landmark()
        .is_some_and(|element| editor.document.map.elements.contains(&element));
    let on = armed || present;

    let painter = ui.painter_at(rect);
    let background = if response.hovered() {
        tint.gamma_multiply(0.38)
    } else {
        tint.gamma_multiply(0.22)
    };
    painter.rect_filled(rect, CornerRadius::same(6), background);
    let outline = if on {
        Stroke::new(2.0, theme::ACCENT)
    } else {
        Stroke::new(1.0, tint.gamma_multiply(0.6))
    };
    painter.rect_stroke(rect, CornerRadius::same(6), outline, StrokeKind::Inside);

    // The picture.
    let area = egui::Rect::from_center_size(
        rect.center_top() + egui::vec2(0.0, PICTURE / 2.0 + 6.0),
        egui::Vec2::splat(PICTURE - 6.0),
    );
    match pictures.and_then(|pictures| Some((pictures, pictures.uv(entry)?))) {
        Some((pictures, uv)) => {
            painter.image(pictures.texture, area, uv, Color32::WHITE);
        }
        None => icons::paint(&painter, area, entry),
    }
    // The name, on at most two lines, in the room below.
    let label_area = egui::Rect::from_min_max(
        egui::pos2(rect.min.x + 4.0, rect.min.y + PICTURE + 6.0),
        egui::pos2(rect.max.x - 4.0, rect.max.y - 3.0),
    );
    let name = label(editor.document, entry);
    let galley = painter.layout(
        name.clone(),
        FontId::proportional(12.5),
        if on {
            theme::ACCENT
        } else {
            Color32::from_gray(225)
        },
        label_area.width(),
    );
    painter.galley(
        label_area.center() - galley.size() / 2.0,
        galley,
        Color32::WHITE,
    );
    if present {
        // A dot in the corner: this landmark is on the map.
        painter.circle_filled(rect.right_top() + egui::vec2(-9.0, 9.0), 4.5, theme::OK);
    }

    let response = response.on_hover_text(format!("{}\n{}", name, entry.hint()));
    if response.clicked() {
        choose(entry, present, editor);
    }
}

/// What clicking the card of `entry` does: arm it, or for a landmark, add or remove it.
fn choose(entry: Entry, present: bool, editor: &mut Editor<'_>) {
    match entry.gesture() {
        Gesture::Landmark => {
            let Some(element) = entry.landmark() else {
                return;
            };
            editor.document.checkpoint_now();
            let landmark = editor.document.toggle_landmark(element);
            editor.selected.set(landmark);
            editor.status.say(format!(
                "{} {}",
                entry.label(),
                if present { "removed" } else { "added" }
            ));
        }
        Gesture::Point if matches!(entry, Entry::Texture(_)) => {
            let Entry::Texture(n) = entry else { return };
            if n >= Surface::CUSTOM_SLOTS {
                editor.status.complain(format!(
                    "The ground can be painted with {} imported textures at most",
                    Surface::CUSTOM_SLOTS
                ));
                return;
            }
            let brush = &mut editor.brush.0;
            brush.mode = BrushMode::Paint;
            brush.surface = Surface::Custom(n);
            *editor.tool = Tool::Terrain;
            editor
                .status
                .say("Painting with it: hold the left button on the terrain");
        }
        Gesture::Point | Gesture::Line | Gesture::Rectangle => {
            *editor.tool = Tool::Place(entry);
            *editor.turn = Turn::default();
        }
    }
}
