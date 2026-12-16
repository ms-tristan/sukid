//! The right-hand panel: the selection's fields, the terrain brush, the map's settings, its
//! problems and everything it holds.

use bevy_egui::egui::{self, RichText};
use sukid_shared::city::{AmbientSound, Awning, Element, FixtureKind, MAX_PARKED_CARS};
use sukid_shared::npc::NpcKind;
use sukid_shared::pack::AssetKind;
use sukid_shared::props::PropKind;
use sukid_shared::sky::Weather;
use sukid_shared::terrain::{DEFAULT_CELL, Surface};

use super::{Editor, theme, transform, widgets};
use crate::brush::Mode as BrushMode;
use crate::camera::CameraRequest;
use crate::document::{Selection, element_label, rest_height};
use crate::gizmo::{Mode, limitation};
use crate::interaction::{delete_selection, duplicate_selection, select_group};
use crate::state::Tool;
use crate::validate::{self, Severity};

/// Undo gestures of the inspector's fields, which don't clash with the tools' presses.
const FIELD_GESTURES: u64 = 100_000_000;
const SEED_GESTURE: u64 = 500_000_000;
const SKY_GESTURE: u64 = 500_000_001;
/// How far apart the gestures of two kinds of thing are, so that no two things share one.
const KIND_STRIDE: u64 = 1_000_000;

/// How far around a building the ground is levelled, in meters.
const LEVEL_MARGIN: f32 = 2.0;

pub fn show(root: &mut egui::Ui, editor: &mut Editor<'_>) {
    egui::Panel::right("inspector")
        .default_size(310.0)
        .size_range(250.0..=520.0)
        .show(root, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    if *editor.tool == Tool::Terrain {
                        terrain_brush(ui, editor);
                        ui.separator();
                    }
                    selection(ui, editor);
                    ui.separator();
                    map(ui, editor);
                    ui.separator();
                    problems(ui, editor);
                    ui.separator();
                    outliner(ui, editor);
                });
        });
}

/// Checks the map, and keeps what was found.
pub fn check_map(editor: &mut Editor<'_>) {
    editor.problems.list = validate::check(editor.document);
    editor.problems.checked = true;
}

// The selection.

fn gesture(selection: Selection) -> u64 {
    FIELD_GESTURES
        + match selection {
            Selection::Element(id) => id.number(),
            Selection::Prop(id) => KIND_STRIDE + id.number(),
            Selection::Creature(id) => 2 * KIND_STRIDE + id.number(),
            Selection::Spawn(id) => 3 * KIND_STRIDE + id.number(),
        }
}

fn kind_of(selection: Selection) -> &'static str {
    match selection {
        Selection::Element(_) => "Element of the city",
        Selection::Prop(_) => "Prop, item or supply",
        Selection::Creature(_) => "Creature",
        Selection::Spawn(_) => "Place for players to appear",
    }
}

fn selection(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    let items = editor.selected.items().to_vec();
    match items.as_slice() {
        [] => {
            ui.heading("Nothing selected");
        }
        [single] if editor.document.contains(*single) => one(ui, editor, *single),
        [_] => {}
        group => many(ui, editor, group),
    }
}

/// The fields of a single thing.
fn one(ui: &mut egui::Ui, editor: &mut Editor<'_>, chosen: Selection) {
    ui.heading(editor.document.describe(chosen));
    widgets::hint(ui, kind_of(chosen));
    ui.add_space(2.0);

    let gesture = gesture(chosen);
    transform::show(ui, editor, chosen, gesture);
    match chosen {
        Selection::Element(_) if editor.document.part(chosen).is_some() => {
            super::part_fields::show(ui, editor, chosen, gesture);
        }
        Selection::Element(_) => element_fields(ui, editor, chosen, gesture),
        Selection::Prop(_) => prop_fields(ui, editor, chosen, gesture),
        Selection::Creature(_) => creature_fields(ui, editor, chosen, gesture),
        Selection::Spawn(_) => {}
    }

    // What the tools can't do to it.
    limitation_hints(ui, editor, &[chosen]);
    actions(ui, editor, chosen);
}

/// Several things: how many of each, and what can be done to all of them.
fn many(ui: &mut egui::Ui, editor: &mut Editor<'_>, items: &[Selection]) {
    ui.heading(format!("{} things selected", items.len()));
    widgets::hint(ui, &breakdown(items));
    limitation_hints(ui, editor, items);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        selection_buttons(ui, editor);
        if ui.button("Select none").on_hover_text("Esc").clicked() {
            editor.selected.clear();
        }
        if editor.document.widened(items).is_some()
            && ui
                .button("Select their group")
                .on_hover_text("G: the group the selected parts are in, then the one above")
                .clicked()
        {
            select_group(editor.document, editor.selected, editor.status);
        }
    });
    if items.iter().any(|item| item.is_prop())
        && ui
            .button("Drop the props on the ground")
            .on_hover_text("Rests each prop of the selection on the ground below it")
            .clicked()
    {
        editor.document.checkpoint_now();
        let moved = editor.document.drop_many(items);
        editor
            .status
            .say(format!("{moved} props dropped on the ground"));
    }
}

/// Focus, duplicate and delete: what every selection can be asked.
fn selection_buttons(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    if ui.button("Focus").on_hover_text("F").clicked() {
        editor.camera.push(CameraRequest::FrameSelection);
    }
    if ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
        duplicate_selection(editor.document, editor.selected, editor.status);
    }
    if ui.button("Delete").on_hover_text("Del").clicked() {
        delete_selection(editor.document, editor.selected, editor.status);
    }
}

/// What the tools can't do to the selection, and why.
fn limitation_hints(ui: &mut egui::Ui, editor: &Editor<'_>, items: &[Selection]) {
    for mode in Mode::ALL {
        if let Some(reason) = limitation(editor.document, items, mode) {
            widgets::hint(ui, &format!("{}: {reason}", mode.label()));
        }
    }
}

/// "3 props, 2 creatures": what a group is made of.
fn breakdown(items: &[Selection]) -> String {
    let count = |matches: fn(&Selection) -> bool| items.iter().filter(|item| matches(item)).count();
    [
        (count(|i| matches!(i, Selection::Element(_))), "elements"),
        (count(|i| matches!(i, Selection::Prop(_))), "props"),
        (count(|i| matches!(i, Selection::Creature(_))), "creatures"),
        (
            count(|i| matches!(i, Selection::Spawn(_))),
            "places to appear",
        ),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| format!("{n} {what}"))
    .collect::<Vec<_>>()
    .join(", ")
}

/// Duplicate, delete, focus, and what a terrain asks of its buildings.
fn actions(ui: &mut egui::Ui, editor: &mut Editor<'_>, chosen: Selection) {
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| selection_buttons(ui, editor));
    if matches!(editor.document.element(chosen), Some(Element::Fixture(_))) {
        let apart = ui.button("Break apart").on_hover_text(
            "Makes each wall, door, lamp and collider of it a part of its own, to move, turn \
             and size; G then selects its groups",
        );
        if apart.clicked() {
            editor.document.checkpoint_now();
            let parts = editor.document.break_apart(chosen);
            editor
                .status
                .say(format!("Broken apart into {} parts", parts.len()));
            editor.selected.select_all(parts);
        }
    }
    if editor.document.map.terrain.is_some() && editor.document.footprint(chosen).is_some() {
        let level = ui
            .button("Level the ground under it")
            .on_hover_text("Buildings stand on the ground under their foot: this makes it flat.");
        if level.clicked() {
            editor.document.checkpoint_now();
            if editor.document.level_under(chosen, LEVEL_MARGIN) {
                editor.status.say("The ground under it is level");
            } else {
                editor.status.say("The ground there is already level");
            }
        }
    }
}

/// What is particular to an element (its transform is in [`transform`]): the city is built again
/// when it changes.
fn element_fields(ui: &mut egui::Ui, editor: &mut Editor<'_>, chosen: Selection, gesture: u64) {
    let Some(&original) = editor.document.element(chosen) else {
        return;
    };
    let mut element = original;
    let particular = matches!(
        element,
        Element::Row(_)
            | Element::Stall(_)
            | Element::Lantern(_)
            | Element::Imported(_)
            | Element::Fixture(_)
            | Element::Clip(_)
            | Element::Ambient(_)
            | Element::Train(_)
    );
    // The names of what the map brings, to choose from.
    let textures: Vec<String> = editor
        .document
        .assets_of(AssetKind::Texture)
        .map(|asset| asset.name.clone())
        .collect();
    let model = match element {
        Element::Imported(model) => editor
            .document
            .nth_asset(AssetKind::Model, usize::from(model.asset))
            .map(|asset| asset.name.clone()),
        _ => None,
    };
    if particular {
        ui.add_space(2.0);
    }
    widgets::rows(ui, "element", |ui| match &mut element {
        Element::Row(row) => {
            widgets::row(ui, "From", |ui| widgets::ground_point(ui, &mut row.start));
            widgets::row(ui, "To", |ui| widgets::ground_point(ui, &mut row.end));
            widgets::row(ui, "Street side", |ui| {
                let flip = ui.button("Flip").clicked();
                if flip {
                    row.facing = -row.facing;
                }
                flip
            });
        }
        Element::Stall(stall) => {
            widgets::row(ui, "Awning", |ui| {
                let red = ui
                    .selectable_value(&mut stall.awning, Awning::Red, "Red")
                    .changed();
                red | ui
                    .selectable_value(&mut stall.awning, Awning::Ochre, "Ochre")
                    .changed()
            });
        }
        Element::Lantern(lantern) => {
            widgets::row(ui, "Light", |ui| {
                ui.checkbox(&mut lantern.lit, "Lights its surroundings")
                    .changed()
            });
        }
        Element::Fixture(fixture) => {
            widgets::row(ui, "Kind", |ui| {
                // Another of the same use: a lamp for a lamp, a building for a building.
                let mut changed = false;
                egui::ComboBox::from_id_salt("fixture-kind")
                    .selected_text(fixture.kind.label())
                    .show_ui(ui, |ui| {
                        let group = fixture.kind.group();
                        for &kind in FixtureKind::ALL.iter().filter(|k| k.group() == group) {
                            changed |= ui
                                .selectable_value(&mut fixture.kind, kind, kind.label())
                                .changed();
                        }
                    });
                changed
            });
        }
        Element::Ambient(ambient) => {
            widgets::row(ui, "Sound", |ui| {
                let mut changed = false;
                egui::ComboBox::from_id_salt("ambient-sound")
                    .selected_text(ambient.sound.label())
                    .show_ui(ui, |ui| {
                        for sound in AmbientSound::ALL {
                            changed |= ui
                                .selectable_value(&mut ambient.sound, sound, sound.label())
                                .changed();
                        }
                    });
                changed
            });
        }
        Element::Train(train) => {
            widgets::row(ui, "Cars", |ui| {
                ui.add(egui::DragValue::new(&mut train.cars).range(1..=MAX_PARKED_CARS))
                    .changed()
            });
        }
        Element::Clip(clip) => {
            widgets::row(ui, "Size", |ui| {
                let mut changed = false;
                for (value, name) in [
                    (&mut clip.size.x, "long"),
                    (&mut clip.size.y, "high"),
                    (&mut clip.size.z, "thick"),
                ] {
                    changed |= ui
                        .add(
                            egui::DragValue::new(value)
                                .range(0.1..=500.0)
                                .speed(0.1)
                                .suffix(format!(" m {name}")),
                        )
                        .changed();
                }
                changed
            });
        }
        Element::Imported(imported) => {
            widgets::row(ui, "Model", |ui| {
                ui.label(model.as_deref().unwrap_or("(missing)"));
                false
            });
            widgets::row(ui, "Covered with", |ui| {
                let shown = imported
                    .texture
                    .and_then(|n| textures.get(usize::from(n)))
                    .map_or("Its own colors", String::as_str);
                let mut changed = false;
                egui::ComboBox::from_id_salt("imported-texture")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        changed |= ui
                            .selectable_value(&mut imported.texture, None, "Its own colors")
                            .changed();
                        for (n, name) in textures.iter().enumerate() {
                            if let Ok(n) = u8::try_from(n) {
                                changed |= ui
                                    .selectable_value(&mut imported.texture, Some(n), name)
                                    .changed();
                            }
                        }
                    });
                changed
            });
        }
        _ => {}
    });
    if element != original {
        editor.document.checkpoint(gesture, editor.now);
        editor.document.replace_element(chosen, element);
    }
}

/// What is particular to a prop: which one it is, and putting it back on the ground.
fn prop_fields(ui: &mut egui::Ui, editor: &mut Editor<'_>, chosen: Selection, gesture: u64) {
    let Some(&original) = editor.document.prop(chosen) else {
        return;
    };
    let mut prop = original;
    widgets::rows(ui, "prop", |ui| {
        widgets::row(ui, "Kind", |ui| prop_kind_box(ui, &mut prop.kind));
    });
    if ui
        .button("Drop on the ground")
        .on_hover_text("Rests it on the ground below it")
        .clicked()
    {
        let at = prop.pose.ground_position();
        prop.pose.position.y = editor.document.ground(at) + rest_height(&prop);
    }
    if prop != original {
        editor.document.checkpoint(gesture, editor.now);
        editor.document.replace_prop(chosen, prop);
    }
}

/// What is particular to a creature: which one it is.
fn creature_fields(ui: &mut egui::Ui, editor: &mut Editor<'_>, chosen: Selection, gesture: u64) {
    let Some(&original) = editor.document.creature(chosen) else {
        return;
    };
    let mut creature = original;
    widgets::rows(ui, "creature", |ui| {
        widgets::row(ui, "Kind", |ui| creature_kind_box(ui, &mut creature.kind));
    });
    if creature != original {
        editor.document.checkpoint(gesture, editor.now);
        editor.document.replace_creature(chosen, creature);
    }
}

fn prop_kind_box(ui: &mut egui::Ui, kind: &mut PropKind) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt("prop-kind")
        .selected_text(kind.definition().label)
        .show_ui(ui, |ui| {
            for candidate in PropKind::all() {
                changed |= ui
                    .selectable_value(kind, candidate, candidate.definition().label)
                    .changed();
            }
        });
    changed
}

fn creature_kind_box(ui: &mut egui::Ui, kind: &mut NpcKind) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt("creature-kind")
        .selected_text(kind.definition().label)
        .show_ui(ui, |ui| {
            for candidate in NpcKind::ALL {
                changed |= ui
                    .selectable_value(kind, candidate, candidate.definition().label)
                    .changed();
            }
        });
    changed
}

// The terrain brush.

fn terrain_brush(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    ui.heading("Terrain brush");
    if editor.document.map.terrain.is_none() {
        ui.label("The map has flat ground only.");
        if ui.button("Add terrain").clicked() {
            add_terrain(editor);
        }
        return;
    }
    let brush = &mut editor.brush.0;
    ui.horizontal(|ui| {
        for mode in BrushMode::ALL {
            ui.selectable_value(&mut brush.mode, mode, mode.label());
        }
    });
    widgets::rows(ui, "brush", |ui| {
        widgets::row(ui, "Radius", |ui| {
            ui.add(egui::Slider::new(&mut brush.radius, 2.0..=120.0).suffix(" m"))
                .changed()
        });
        let label = match brush.mode {
            BrushMode::Raise | BrushMode::Lower => Some("Speed"),
            BrushMode::Smooth | BrushMode::Flatten => Some("Strength"),
            BrushMode::Paint => None,
        };
        if let Some(label) = label {
            widgets::row(ui, label, |ui| {
                ui.add(egui::Slider::new(&mut brush.strength, 0.5..=30.0))
                    .changed()
            });
        }
        if brush.mode == BrushMode::Flatten {
            widgets::row(ui, "Height", |ui| {
                ui.add(egui::Slider::new(&mut brush.height, 0.0..=60.0).suffix(" m"))
                    .changed()
            });
        }
    });
    if brush.mode == BrushMode::Paint {
        let textures: Vec<String> = editor
            .document
            .assets_of(AssetKind::Texture)
            .map(|asset| asset.name.clone())
            .take(usize::from(Surface::CUSTOM_SLOTS))
            .collect();
        ui.horizontal_wrapped(|ui| {
            for surface in Surface::BUILT_IN {
                ui.selectable_value(&mut brush.surface, surface, surface.label());
            }
            for (slot, name) in (0..).zip(&textures) {
                ui.selectable_value(&mut brush.surface, Surface::Custom(slot), name);
            }
        });
        widgets::hint(
            ui,
            "Ctrl+click on the map picks up what is painted under the mouse.",
        );
    }
    if brush.mode == BrushMode::Flatten {
        widgets::hint(
            ui,
            "Ctrl+click on the map picks the height under the mouse.",
        );
    }
}

fn add_terrain(editor: &mut Editor<'_>) {
    editor.document.checkpoint_now();
    match editor.document.add_terrain(DEFAULT_CELL) {
        Ok(()) => {}
        Err(error) => editor.status.complain(error.to_string()),
    }
}

// The map.

fn map(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    widgets::section(ui, "Map", |ui| {
        widgets::rows(ui, "map", |ui| {
            let mut seed = editor.document.map.seed;
            widgets::row(ui, "Seed", |ui| {
                let changed = ui.add(egui::DragValue::new(&mut seed)).changed();
                if changed {
                    editor.document.checkpoint(SEED_GESTURE, editor.now);
                    editor.document.map.seed = seed;
                    editor.document.touch_city();
                }
                changed
            });
            let mut half = editor.document.map.half_extent;
            let mut changed = false;
            widgets::row(ui, "Half size", |ui| {
                changed = widgets::half_size(ui, &mut half);
                changed
            });
            // Resizing rebuilds the terrain: only once the mouse is up.
            if changed && ui.input(|input| !input.pointer.any_down()) {
                editor.document.checkpoint_now();
                editor.document.resize(half);
            }
        });
        ui.separator();
        sky_section(ui, editor);
        terrain_section(ui, editor);
        ui.separator();
        assets_section(ui, editor);
    });
}

/// The time of day and the weather the map starts with, shown in the view as they will be.
fn sky_section(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    const WEATHERS: [(Weather, &str); 5] = [
        (Weather::Clear, "Clear"),
        (Weather::Overcast, "Overcast"),
        (Weather::Rain, "Rain"),
        (Weather::Fog, "Fog"),
        (Weather::Snow, "Snow"),
    ];
    ui.label("Sky");
    let mut sky = editor.document.map.sky;
    widgets::rows(ui, "sky", |ui| {
        widgets::row(ui, "Time", |ui| {
            let mut hours = f64::from(sky.time) * 24.0;
            let slider = egui::Slider::new(&mut hours, 0.0..=23.98).custom_formatter(|hours, _| {
                format!("{:02}:{:02}", hours as u32, (hours.fract() * 60.0) as u32)
            });
            let changed = ui.add(slider).changed();
            if changed {
                sky.time = (hours / 24.0) as f32;
            }
            changed
        });
        widgets::row(ui, "Weather", |ui| {
            let name = WEATHERS.iter().find(|(weather, _)| *weather == sky.weather);
            egui::ComboBox::from_id_salt("weather")
                .selected_text(name.map_or("", |(_, name)| name))
                .show_ui(ui, |ui| {
                    for (weather, name) in WEATHERS {
                        ui.selectable_value(&mut sky.weather, weather, name);
                    }
                });
            false
        });
    });
    ui.checkbox(&mut sky.frozen, "Keep this time and weather")
        .on_hover_text("Otherwise the day goes by and the weather changes, from this start.");
    ui.checkbox(&mut sky.permanent_snow, "Snow stays on the ground")
        .on_hover_text(
            "For a map made for the snow: the ground is white whatever the weather, and never melts. \
             Otherwise the snow that falls melts away when the weather changes.",
        );
    widgets::hint(ui, "Rain and snow are only drawn in the game, not here.");
    if sky != editor.document.map.sky {
        editor.document.checkpoint(SKY_GESTURE, editor.now);
        editor.document.map.sky = sky;
    }
    ui.separator();
}

/// What the map brings along: its models and textures, and how to take them out.
fn assets_section(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    ui.label("Imported assets");
    if editor.document.assets.is_empty() {
        widgets::hint(ui, "None");
        return;
    }
    let total: usize = editor
        .document
        .assets
        .iter()
        .map(|asset| asset.bytes.len())
        .sum();
    widgets::hint(
        ui,
        &format!(
            "{} files, {:.1} MB",
            editor.document.assets.len(),
            total as f32 / 1_000_000.0
        ),
    );
    let mut remove = None;
    for kind in [AssetKind::Model, AssetKind::Texture] {
        for (n, asset) in editor.document.assets_of(kind).enumerate() {
            let used = editor.document.uses_of(kind, n);
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} ({:.0} kB)",
                    asset.name,
                    asset.bytes.len() as f32 / 1000.0
                ));
                let button = ui.small_button("Remove").on_hover_text(if used > 0 {
                    "Still used: take what uses it away first"
                } else {
                    "Takes it out of the map"
                });
                if button.clicked() {
                    remove = Some((kind, n));
                }
            });
        }
    }
    if let Some((kind, n)) = remove
        && let Err(error) = editor.document.remove_asset(kind, n)
    {
        editor.status.complain(error);
    }
}

fn terrain_section(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    ui.add_space(4.0);
    let Some(terrain) = &editor.document.map.terrain else {
        ui.label("Flat ground, no terrain.");
        if ui.button("Add terrain").clicked() {
            add_terrain(editor);
        }
        return;
    };
    ui.label(format!(
        "Terrain: {} x {} samples, {:.1} m apart, up to {:.1} m high",
        terrain.columns(),
        terrain.rows(),
        terrain.cell(),
        terrain.highest()
    ));
    ui.horizontal_wrapped(|ui| {
        if ui
            .button("Drop props on the ground")
            .on_hover_text("After sculpting: rests every prop on the ground below it")
            .clicked()
        {
            editor.document.checkpoint_now();
            let moved = editor.document.drop_props();
            editor
                .status
                .say(format!("{moved} props dropped on the ground"));
        }
        if ui.button("Remove the terrain").clicked() {
            editor.document.checkpoint_now();
            editor.document.remove_terrain();
        }
    });
}

// Problems and the list of everything.

fn problems(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    widgets::section(ui, "Problems", |ui| {
        if ui.button("Check the map").clicked() {
            check_map(editor);
        }
        if !editor.problems.checked {
            return;
        }
        let mut go_to = None;
        for problem in &editor.problems.list {
            let color = match problem.severity {
                Severity::Error => theme::ERROR,
                Severity::Warning => theme::WARNING,
            };
            let text = RichText::new(&problem.message).color(color);
            if let Some(at) = problem.at {
                let response = ui
                    .selectable_label(false, text)
                    .on_hover_text("Click to select it");
                if response.clicked() {
                    go_to = go_to.or(Some(at));
                }
            } else {
                ui.label(text);
            }
        }
        if let Some(at) = go_to {
            editor.selected.select(at);
            *editor.tool = Tool::Select;
            editor.camera.push(CameraRequest::FrameSelection);
        }
    });
}

fn outliner(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    widgets::section(ui, "Everything on the map", |ui| {
        let counts = (
            editor.document.map.elements.len(),
            editor.document.map.props.len(),
            editor.document.map.creatures.len(),
            editor.document.map.spawns.len(),
        );
        let additive = ui.input(|input| input.modifiers.shift || input.modifiers.command);
        let current = editor.selected.clone();
        let mut picked = None;
        let mut pick = |ui: &mut egui::Ui, selection: Selection, label: String| {
            let response = ui.selectable_label(current.contains(selection), label);
            if response.clicked() || response.double_clicked() {
                picked = Some((selection, response.double_clicked()));
            }
        };
        let document = &*editor.document;
        group(ui, "Elements", counts.0, |ui| {
            for (id, element) in document.elements() {
                pick(ui, id, element_label(element));
            }
        });
        group(ui, "Props", counts.1, |ui| {
            for (id, prop) in document.props() {
                pick(ui, id, prop.kind.definition().label.into());
            }
        });
        group(ui, "Creatures", counts.2, |ui| {
            for (id, creature) in document.creatures() {
                pick(ui, id, creature.kind.definition().label.into());
            }
        });
        group(ui, "Spawns", counts.3, |ui| {
            for (i, (id, _)) in document.spawns().enumerate() {
                pick(ui, id, format!("Spawn {}", i + 1));
            }
        });
        if let Some((selection, go)) = picked {
            if additive {
                editor.selected.toggle(selection);
            } else {
                editor.selected.select(selection);
            }
            *editor.tool = Tool::Select;
            if go {
                editor.camera.push(CameraRequest::FrameSelection);
            }
        }
    });
}

/// A collapsible list with its count, in a box that scrolls once it is long.
fn group(ui: &mut egui::Ui, title: &str, count: usize, add_items: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(format!("{title} ({count})"))
        .id_salt(title)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(title)
                .max_height(220.0)
                .show(ui, add_items);
        });
}
