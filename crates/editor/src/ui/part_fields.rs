//! The fields of a part of the map (see [`Part`]): its size along each side, what it is made of,
//! what it stops, and the groups it is in, each a button selecting the whole of it.

use bevy::math::Vec3;
use bevy_egui::egui;
use sukid_shared::city::{AmbientSound, LampKind, MAX_PART_SIZE, Material, Part, PartShape};
use sukid_shared::doors::DoorStyle;

use super::{Editor, widgets};
use crate::document::Selection;

pub(super) fn show(ui: &mut egui::Ui, editor: &mut Editor<'_>, chosen: Selection, gesture: u64) {
    let Some(original) = editor.document.part(chosen) else {
        return;
    };
    let mut part = original;
    ui.add_space(2.0);
    widgets::rows(ui, "part", |ui| fields(ui, &mut part));
    if part != original {
        editor.document.checkpoint(gesture, editor.now);
        if !editor.document.set_part(chosen, part) {
            editor.status.say("A part can't be that size");
        }
    }
    groups(ui, editor, chosen);
}

fn fields(ui: &mut egui::Ui, part: &mut Part) {
    let shape = &mut part.shape;
    if let Some(mut size) = shape.size() {
        let names = match shape {
            PartShape::Slope { .. } => ["long", "thick", "wide"],
            PartShape::Opening { .. } => ["long", "deep", "wide"],
            _ => ["x", "y", "z"],
        };
        let changed = widgets::row(ui, "Size", |ui| size_fields(ui, &mut size, names));
        if changed {
            shape.set_size(size);
        }
    }
    match shape {
        PartShape::Box {
            material,
            solid,
            tilt,
            faces,
            ..
        } => {
            widgets::row(ui, "Material", |ui| {
                material_box(ui, "part-material", material)
            });
            widgets::row(ui, "Solid", |ui| {
                let tilted = *tilt != bevy::math::Vec2::ZERO;
                let response = ui.add_enabled(
                    !tilted,
                    egui::Checkbox::new(solid, "Stops bodies, props and shots"),
                );
                let response = if tilted {
                    response.on_disabled_hover_text("A tilted box is never solid: add a collider")
                } else {
                    response
                };
                response.changed()
            });
            if !faces.are_plain() {
                widgets::row(ui, "Faces", |ui| {
                    let all = faces.all();
                    let hidden = all
                        .iter()
                        .filter(|face| **face == sukid_shared::city::Face::Hidden)
                        .count();
                    let painted = all.len()
                        - hidden
                        - all
                            .iter()
                            .filter(|face| **face == sukid_shared::city::Face::Same)
                            .count();
                    ui.label(format!("{hidden} hidden, {painted} of another material"));
                    let plain = ui
                        .button("Make plain")
                        .on_hover_text("Every face drawn, of the box's material");
                    if plain.clicked() {
                        *faces = Default::default();
                    }
                    plain.clicked()
                });
            }
        }
        PartShape::Collider { clip, .. } => {
            widgets::row(ui, "Stops", |ui| {
                let all = ui.selectable_value(clip, false, "Everything").changed();
                all | ui
                    .selectable_value(clip, true, "Bodies only")
                    .on_hover_text("An invisible wall: props and shots go through it")
                    .changed()
            });
        }
        PartShape::Slope { rise, .. } => {
            widgets::row(ui, "Rises", |ui| {
                ui.add(
                    egui::DragValue::new(rise)
                        .range(-MAX_PART_SIZE..=MAX_PART_SIZE)
                        .speed(0.05)
                        .suffix(" m"),
                )
                .changed()
            });
        }
        PartShape::Door {
            style,
            locked,
            reverse,
        } => {
            widgets::row(ui, "Door", |ui| {
                let mut changed = false;
                egui::ComboBox::from_id_salt("part-door")
                    .selected_text(format!("{style:?}"))
                    .show_ui(ui, |ui| {
                        for option in DoorStyle::ALL {
                            changed |= ui
                                .selectable_value(style, option, format!("{option:?}"))
                                .changed();
                        }
                    });
                changed
            });
            widgets::row(ui, "", |ui| ui.checkbox(locked, "Locked").changed());
            widgets::row(ui, "", |ui| {
                ui.checkbox(reverse, "Hung the other way")
                    .on_hover_text("A gate's other leaf: it opens towards the same side")
                    .changed()
            });
        }
        PartShape::Lamp {
            kind,
            intensity,
            range,
            flicker,
        } => {
            widgets::row(ui, "Light", |ui| {
                let mut changed = false;
                egui::ComboBox::from_id_salt("part-lamp")
                    .selected_text(format!("{kind:?}"))
                    .show_ui(ui, |ui| {
                        for option in LampKind::ALL {
                            changed |= ui
                                .selectable_value(kind, option, format!("{option:?}"))
                                .changed();
                        }
                    });
                changed
            });
            widgets::row(ui, "Brightness", |ui| {
                ui.add(
                    egui::DragValue::new(intensity)
                        .range(1_000.0..=2_000_000.0)
                        .speed(1_000.0),
                )
                .on_hover_text("A street lamp gives 350,000")
                .changed()
            });
            widgets::row(ui, "Reach", |ui| {
                ui.add(
                    egui::DragValue::new(range)
                        .range(0.5..=100.0)
                        .speed(0.1)
                        .suffix(" m"),
                )
                .changed()
            });
            widgets::row(ui, "", |ui| {
                ui.checkbox(flicker, "Failing")
                    .on_hover_text("Its light comes and goes")
                    .changed()
            });
        }
        PartShape::Bore {
            length,
            bend,
            lining,
        } => {
            path_fields(ui, length, bend);
            widgets::row(ui, "Lining", |ui| material_box(ui, "part-lining", lining));
        }
        PartShape::Rail { length, bend } => path_fields(ui, length, bend),
        PartShape::Sound(sound) => {
            widgets::row(ui, "Sound", |ui| {
                let mut changed = false;
                egui::ComboBox::from_id_salt("part-sound")
                    .selected_text(sound.label())
                    .show_ui(ui, |ui| {
                        for option in AmbientSound::ALL {
                            changed |= ui.selectable_value(sound, option, option.label()).changed();
                        }
                    });
                changed
            });
        }
        PartShape::Water { drop, speed, .. } => {
            widgets::row(ui, "Drops", |ui| {
                ui.add(
                    egui::DragValue::new(drop)
                        .range(-MAX_PART_SIZE..=MAX_PART_SIZE)
                        .speed(0.05)
                        .suffix(" m"),
                )
                .on_hover_text("From where it comes in to where it goes out: steep, it falls")
                .changed()
            });
            widgets::row(ui, "Flows", |ui| {
                ui.add(
                    egui::DragValue::new(speed)
                        .range(0.0..=30.0)
                        .speed(0.05)
                        .suffix(" m/s"),
                )
                .on_hover_text("Along its length: whoever goes in deeper than a wade drowns")
                .changed()
            });
        }
        PartShape::Swing { length, seat } => {
            widgets::row(ui, "Chains", |ui| {
                ui.add(
                    egui::DragValue::new(length)
                        .range(0.2..=sukid_shared::city::MAX_CHAIN)
                        .speed(0.01)
                        .suffix(" m"),
                )
                .on_hover_text("How far below its bar the seat hangs")
                .changed()
            });
            widgets::row(ui, "Seat", |ui| size_fields(ui, seat, ["x", "y", "z"]));
        }
        PartShape::Model { .. }
        | PartShape::Perch
        | PartShape::Portal
        | PartShape::Opening { .. }
        | PartShape::Interior { .. } => {}
    }
}

/// The length and the bend of a rail or a tunnel's shell, the bend in degrees.
fn path_fields(ui: &mut egui::Ui, length: &mut f32, bend: &mut f32) {
    widgets::row(ui, "Length", |ui| {
        ui.add(
            egui::DragValue::new(length)
                .range(0.5..=MAX_PART_SIZE)
                .speed(0.1)
                .suffix(" m"),
        )
        .changed()
    });
    widgets::row(ui, "Bends", |ui| {
        let mut degrees = bend.to_degrees();
        let changed = ui
            .add(
                egui::DragValue::new(&mut degrees)
                    .range(-360.0..=360.0)
                    .speed(0.5)
                    .suffix("°"),
            )
            .on_hover_text("Over its length, to the left when positive")
            .changed();
        if changed {
            *bend = degrees.to_radians();
        }
        changed
    });
}

/// Three lengths, in meters.
fn size_fields(ui: &mut egui::Ui, size: &mut Vec3, names: [&str; 3]) -> bool {
    let mut changed = false;
    for (value, name) in [&mut size.x, &mut size.y, &mut size.z]
        .into_iter()
        .zip(names)
    {
        changed |= ui
            .add(
                egui::DragValue::new(value)
                    .range(0.01..=MAX_PART_SIZE)
                    .speed(0.01)
                    .max_decimals(3)
                    .suffix(format!(" {name}")),
            )
            .changed();
    }
    changed
}

/// A list of the materials, by their names.
fn material_box(ui: &mut egui::Ui, id: &str, material: &mut Material) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(material.name().replace('_', " "))
        .height(320.0)
        .show_ui(ui, |ui| {
            for &option in Material::ALL {
                changed |= ui
                    .selectable_value(material, option, option.name().replace('_', " "))
                    .changed();
            }
        });
    changed
}

/// The groups the part is in, from the widest: each button selects all of it.
fn groups(ui: &mut egui::Ui, editor: &mut Editor<'_>, chosen: Selection) {
    let Some(path) = editor.document.group_of(chosen).map(str::to_owned) else {
        return;
    };
    ui.add_space(4.0);
    widgets::hint(ui, "In the groups (G selects the next one up):");
    let mut chosen_group = None;
    ui.horizontal_wrapped(|ui| {
        let mut prefix = String::new();
        for (index, segment) in path.split('/').enumerate() {
            if index > 0 {
                ui.label("›");
                prefix.push('/');
            }
            prefix.push_str(segment);
            if ui
                .small_button(segment)
                .on_hover_text("Selects all of it")
                .clicked()
            {
                chosen_group = Some(prefix.clone());
            }
        }
    });
    if let Some(group) = chosen_group {
        let members = editor.document.members(&group);
        editor
            .status
            .say(format!("{group}: {} parts", members.len()));
        editor.selected.select_all(members);
    }
}
