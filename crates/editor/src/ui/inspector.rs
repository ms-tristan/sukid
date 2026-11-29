//! The right-hand panel: the selection's fields, the terrain brush, the map's settings, its
//! problems and everything it holds.

use bevy::math::{Vec2, Vec3};
use bevy_egui::egui::{self, RichText};
use sukid_shared::city::{Awning, CouncilPalace, Element, TownHall};
use sukid_shared::npc::NpcKind;
use sukid_shared::props::PropKind;
use sukid_shared::terrain::{DEFAULT_CELL, MAX_SAMPLES};

use super::{Editor, theme, widgets};
use crate::brush::Mode as BrushMode;
use crate::camera::CameraRequest;
use crate::document::{Selection, element_label, rest_height};
use crate::gizmo::{Mode, limitation};
use crate::interaction::{delete_selection, duplicate_selection};
use crate::state::Tool;
use crate::validate::{self, Severity};

/// Undo gestures of the inspector's fields, which don't clash with the tools' presses.
const FIELD_GESTURES: u64 = 100_000_000;
const SEED_GESTURE: u64 = 500_000_000;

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
    editor.problems.list = validate::check(&editor.document.map);
    editor.problems.checked = true;
}

// The selection.

fn gesture(selection: Selection) -> u64 {
    FIELD_GESTURES
        + match selection {
            Selection::Element(i) => i as u64,
            Selection::Prop(i) => 1_000_000 + i as u64,
            Selection::Creature(i) => 2_000_000 + i as u64,
            Selection::Spawn(i) => 3_000_000 + i as u64,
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
            widgets::hint(
                ui,
                "Click something on the map, drag a box round several, or pick them in the list below.",
            );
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

    let now = editor.now;
    let gesture = gesture(chosen);
    let edited = match chosen {
        Selection::Element(i) => element_fields(ui, editor, i, gesture),
        Selection::Prop(i) => prop_fields(ui, editor, i, gesture, now),
        Selection::Creature(i) => creature_fields(ui, editor, i, gesture, now),
        Selection::Spawn(i) => spawn_fields(ui, editor, i, gesture, now),
    };
    if let Some(city) = edited {
        if city {
            editor.document.touch_city();
        }
        editor.document.touch_objects();
    }

    // What the tools can't do to it.
    for mode in Mode::ALL {
        if let Some(reason) = limitation(editor.document, &[chosen], mode) {
            widgets::hint(ui, &format!("{}: {reason}", mode.label()));
        }
    }
    actions(ui, editor, chosen);
}

/// Several things: how many of each, and what can be done to all of them.
fn many(ui: &mut egui::Ui, editor: &mut Editor<'_>, items: &[Selection]) {
    ui.heading(format!("{} things selected", items.len()));
    widgets::hint(ui, &breakdown(items));
    widgets::hint(
        ui,
        "They move and turn together. Shift+click adds or removes one; Esc selects nothing.",
    );
    for mode in Mode::ALL {
        if let Some(reason) = limitation(editor.document, items, mode) {
            widgets::hint(ui, &format!("{}: {reason}", mode.label()));
        }
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Focus").on_hover_text("F").clicked() {
            editor.camera.push(CameraRequest::FrameSelection);
        }
        if ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
            duplicate_selection(editor.document, editor.selected, editor.status);
        }
        if ui.button("Delete").on_hover_text("Del").clicked() {
            delete_selection(editor.document, editor.selected, editor.status);
        }
        if ui.button("Select none").on_hover_text("Esc").clicked() {
            editor.selected.clear();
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
    ui.horizontal_wrapped(|ui| {
        if ui.button("Focus").on_hover_text("F").clicked() {
            editor.camera.push(CameraRequest::FrameSelection);
        }
        if ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
            duplicate_selection(editor.document, editor.selected, editor.status);
        }
        if ui.button("Delete").on_hover_text("Del").clicked() {
            delete_selection(editor.document, editor.selected, editor.status);
        }
    });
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

/// Fields of an element. Returns `Some(true)` if it changed.
fn element_fields(
    ui: &mut egui::Ui,
    editor: &mut Editor<'_>,
    index: usize,
    gesture: u64,
) -> Option<bool> {
    let original = editor.document.map.elements[index];
    let mut element = original;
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
        Element::Rooftops(block) => {
            widgets::row(ui, "West / east", |ui| {
                let west = widgets::meters(ui, &mut block.x0, 0.5);
                west | widgets::meters(ui, &mut block.x1, 0.5)
            });
            widgets::row(ui, "North / south", |ui| {
                let north = widgets::meters(ui, &mut block.z0, 0.5);
                north | widgets::meters(ui, &mut block.z1, 0.5)
            });
        }
        Element::TownHall(TownHall { x, z }) | Element::CouncilPalace(CouncilPalace { x, z }) => {
            widgets::row(ui, "Position", |ui| {
                let mut at = Vec2::new(*x, *z);
                let changed = widgets::ground_point(ui, &mut at);
                (*x, *z) = (at.x, at.y);
                changed
            });
        }
        Element::Fountain(fountain) => {
            widgets::row(ui, "Position", |ui| {
                widgets::ground_point(ui, &mut fountain.center)
            });
        }
        Element::Stall(stall) => {
            widgets::row(ui, "Position", |ui| {
                widgets::ground_point(ui, &mut stall.at)
            });
            widgets::row(ui, "Awning", |ui| {
                let red = ui
                    .selectable_value(&mut stall.awning, Awning::Red, "Red")
                    .changed();
                red | ui
                    .selectable_value(&mut stall.awning, Awning::Ochre, "Ochre")
                    .changed()
            });
        }
        Element::Bench(bench) => {
            widgets::row(ui, "Position", |ui| {
                widgets::ground_point(ui, &mut bench.at)
            });
            widgets::row(ui, "Facing", |ui| {
                let turn = ui.button("Turn a quarter").clicked();
                if turn {
                    bench.facing = Vec2::new(-bench.facing.y, bench.facing.x);
                }
                turn
            });
        }
        Element::Tree(tree) => {
            widgets::row(ui, "Position", |ui| widgets::ground_point(ui, &mut tree.at));
        }
        Element::Lantern(lantern) => {
            widgets::row(ui, "Position", |ui| {
                widgets::ground_point(ui, &mut lantern.at)
            });
            widgets::row(ui, "Light", |ui| {
                ui.checkbox(&mut lantern.lit, "Lights its surroundings")
                    .changed()
            });
        }
        _ => {
            ui.label("Laid out for the town square");
            ui.end_row();
        }
    });
    (element != original).then(|| {
        editor.document.checkpoint(gesture, editor.now);
        editor.document.map.elements[index] = element;
        true
    })
}

fn prop_fields(
    ui: &mut egui::Ui,
    editor: &mut Editor<'_>,
    index: usize,
    gesture: u64,
    now: f64,
) -> Option<bool> {
    let original = editor.document.map.props[index];
    let mut prop = original;
    widgets::rows(ui, "prop", |ui| {
        widgets::row(ui, "Kind", |ui| prop_kind_box(ui, &mut prop.kind));
        widgets::row(ui, "Position", |ui| {
            ui.label("x");
            let x = widgets::meters(ui, &mut prop.position.x, 0.5);
            ui.label("z");
            x | widgets::meters(ui, &mut prop.position.z, 0.5)
        });
        widgets::row(ui, "Height", |ui| {
            widgets::meters(ui, &mut prop.position.y, 0.1)
        });
        widgets::row(ui, "Facing", |ui| widgets::angle(ui, &mut prop.yaw));
    });
    if ui
        .button("Drop on the ground")
        .on_hover_text("Rests it on the ground below it")
        .clicked()
    {
        let at = Vec2::new(prop.position.x, prop.position.z);
        prop.position.y = editor.document.ground(at) + rest_height(prop.kind, prop.yaw);
    }
    (prop != original).then(|| {
        editor.document.checkpoint(gesture, now);
        editor.document.map.props[index] = prop;
        false
    })
}

fn creature_fields(
    ui: &mut egui::Ui,
    editor: &mut Editor<'_>,
    index: usize,
    gesture: u64,
    now: f64,
) -> Option<bool> {
    let original = editor.document.map.creatures[index];
    let mut creature = original;
    widgets::rows(ui, "creature", |ui| {
        widgets::row(ui, "Kind", |ui| creature_kind_box(ui, &mut creature.kind));
        widgets::row(ui, "Position", |ui| {
            widgets::ground_point(ui, &mut creature.at)
        });
        widgets::row(ui, "Facing", |ui| widgets::angle(ui, &mut creature.yaw));
    });
    (creature != original).then(|| {
        editor.document.checkpoint(gesture, now);
        editor.document.map.creatures[index] = creature;
        false
    })
}

fn spawn_fields(
    ui: &mut egui::Ui,
    editor: &mut Editor<'_>,
    index: usize,
    gesture: u64,
    now: f64,
) -> Option<bool> {
    let original = editor.document.map.spawns[index];
    let mut at = Vec2::new(original.x, original.z);
    widgets::rows(ui, "spawn", |ui| {
        widgets::row(ui, "Position", |ui| widgets::ground_point(ui, &mut at));
    });
    (at != Vec2::new(original.x, original.z)).then(|| {
        editor.document.checkpoint(gesture, now);
        editor.document.map.spawns[index] = Vec3::new(at.x, editor.document.ground(at), at.y);
        false
    })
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
            BrushMode::Raise | BrushMode::Lower => "Speed",
            BrushMode::Smooth | BrushMode::Flatten => "Strength",
        };
        widgets::row(ui, label, |ui| {
            ui.add(egui::Slider::new(&mut brush.strength, 0.5..=30.0))
                .changed()
        });
        if brush.mode == BrushMode::Flatten {
            widgets::row(ui, "Height", |ui| {
                ui.add(egui::Slider::new(&mut brush.height, 0.0..=60.0).suffix(" m"))
                    .changed()
            });
        }
    });
    if brush.mode == BrushMode::Flatten {
        widgets::hint(
            ui,
            "Ctrl+click on the map picks the height under the mouse.",
        );
    }
    widgets::hint(
        ui,
        "[ and ] resize the brush. Hold the left mouse button to paint.",
    );
}

fn add_terrain(editor: &mut Editor<'_>) {
    editor.document.checkpoint_now();
    match editor.document.add_terrain(DEFAULT_CELL) {
        Ok(()) => editor
            .status
            .say("Terrain added: pick the Terrain tool (2) to shape it"),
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
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut half.x)
                            .speed(1.0)
                            .range(8.0..=1_000.0)
                            .suffix(" m"),
                    )
                    .changed();
                ui.label("x");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut half.y)
                            .speed(1.0)
                            .range(8.0..=1_000.0)
                            .suffix(" m"),
                    )
                    .changed();
                changed
            });
            // Resizing rebuilds the terrain: only once the mouse is up.
            if changed && ui.input(|input| !input.pointer.any_down()) {
                editor.document.checkpoint_now();
                editor.document.resize(half);
            }
        });
        terrain_section(ui, editor);
    });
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
    widgets::hint(ui, &format!("At most {MAX_SAMPLES} samples per map."));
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
            widgets::hint(ui, "Not checked yet: saving checks it too.");
            return;
        }
        if editor.problems.list.is_empty() {
            ui.label(RichText::new("Nothing wrong found.").color(theme::OK));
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
        widgets::hint(
            ui,
            "Click to select, Shift+click to add, double-click to go there.",
        );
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
        let map = &editor.document.map;
        group(ui, "Elements", counts.0, |ui| {
            for (i, element) in map.elements.iter().enumerate() {
                pick(ui, Selection::Element(i), element_label(element));
            }
        });
        group(ui, "Props", counts.1, |ui| {
            for (i, prop) in map.props.iter().enumerate() {
                pick(ui, Selection::Prop(i), prop.kind.definition().label.into());
            }
        });
        group(ui, "Creatures", counts.2, |ui| {
            for (i, creature) in map.creatures.iter().enumerate() {
                pick(
                    ui,
                    Selection::Creature(i),
                    creature.kind.definition().label.into(),
                );
            }
        });
        group(ui, "Spawns", counts.3, |ui| {
            for i in 0..counts.3 {
                pick(ui, Selection::Spawn(i), format!("Spawn {}", i + 1));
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
