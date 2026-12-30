//! The ammunition counter, over the slots while a gun is in hand: its name, the rounds in its
//! magazine in big figures, the rounds carried next to them, and a bar for the magazine that fills
//! back up as the gun is reloaded. What the player should do about it takes the place of the name.
//!
//! In the style of the time, it's alive: a shot knocks the figure, a reload makes it bounce in, an
//! empty magazine turns it red and blinks, and rounds picked up count up into the total. It shows
//! the predicted state of the local player, so it follows the trigger at once.

use super::hotbar;
use super::hud::{Hud, MARGIN};
use super::players::LocalPlayer;
use crate::AppState;
use crate::gamepad::ActiveGamepad;
use crate::settings::{Action, Settings};
use crate::ui::{self, DISPLAY_FONT, palette};
use bevy::math::ops;
use bevy::picking::Pickable;
use bevy::prelude::*;
use lightyear::prelude::LocalTimeline;
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::items::{ItemKind, LastUse, UseKind};

/// How big the figures are, in lines of the picture.
const LOADED_SIZE: f32 = 28.0;
const CARRIED_SIZE: f32 = 15.0;
/// How long a change bounces, in seconds, and how much bigger it starts.
const POP_DURATION: f32 = 0.18;
const SHOT_POP: f32 = 0.2;
const RELOAD_POP: f32 = 0.45;
/// Rounds picked up or loaded count into the total this fast, in rounds per second.
const COUNT_SPEED: f32 = 90.0;
/// How fast warnings blink, in blinks per second.
const BLINK: f32 = 2.5;
/// How far over the slots it is, in lines.
const GAP: f32 = 3.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn);
    app.add_systems(Update, update.run_if(in_state(AppState::InGame)));
}

#[derive(Component)]
struct Counter;

/// The rounds in the magazine.
#[derive(Component)]
struct Loaded;

/// The rounds carried.
#[derive(Component)]
struct Carried;

/// The fill of the magazine's bar.
#[derive(Component)]
struct MagazineBar;

/// The gun's name, or what the player should do: reload, find rounds.
#[derive(Component)]
struct Label;

/// What the counter showed last, and how it's animated.
#[derive(Default)]
struct Shown {
    /// The gun's slot and rounds in its magazine.
    loaded: Option<(SelectedSlot, u16)>,
    /// The total carried, as it's counted (it catches up with the real one).
    carried: f32,
    /// Time since the last change of the magazine, and how big that change bounced.
    pop: (f32, f32),
    time: f32,
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Name::new("Ammunition counter"),
        Hud,
        DespawnOnExit(AppState::InGame),
        Counter,
        Node {
            position_type: PositionType::Absolute,
            right: px(MARGIN),
            width: px(hotbar::WIDTH),
            flex_direction: FlexDirection::Column,
            padding: UiRect::new(px(10), px(10), px(0), px(6)),
            display: Display::None,
            ..default()
        },
        BackgroundColor(palette::PLATE),
        Pickable::IGNORE,
        children![
            (
                Node {
                    align_items: AlignItems::Baseline,
                    column_gap: px(5),
                    ..default()
                },
                children![
                    (
                        Label,
                        Text::default(),
                        ui::GlyphText::default(),
                        ui::KeyHints,
                        TextFont::from_font_size(13.0),
                        TextColor(palette::TEXT_MUTED),
                        TextLayout::no_wrap(),
                        Node {
                            flex_grow: 1.0,
                            ..default()
                        },
                    ),
                    (
                        Loaded,
                        Text::default(),
                        TextFont::from_font_size(LOADED_SIZE).with_font(DISPLAY_FONT),
                        TextColor(palette::TEXT),
                        UiTransform::default(),
                    ),
                    (
                        Carried,
                        Text::default(),
                        TextFont::from_font_size(CARRIED_SIZE).with_font(DISPLAY_FONT),
                        TextColor(palette::TEXT_MUTED),
                    ),
                ],
            ),
            (
                Node {
                    height: px(3),
                    ..default()
                },
                BackgroundColor(palette::FIELD_HOVERED),
                children![(
                    MagazineBar,
                    Node {
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(palette::TEXT),
                )],
            ),
        ],
    ));
}

/// What the counter shows of a gun, or of a throat's breath, or of a flash's charge.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reading {
    loaded: u16,
    capacity: u16,
    carried: u16,
    /// What it tells of what fills up by itself: a breath or a charge, not rounds.
    recovers: Option<&'static str>,
    /// How far a reload went, if one is going on.
    reloading: Option<f32>,
}

impl Reading {
    /// What the player should be told.
    fn warning(&self, reload_key: &str) -> Option<String> {
        if let Some(recovers) = self.recovers {
            return (self.loaded < self.capacity).then(|| recovers.to_owned());
        }
        match (self.reloading, self.loaded, self.carried) {
            (Some(_), ..) => Some("RELOADING".to_owned()),
            (None, 0, 0) => Some("NO AMMO".to_owned()),
            (None, 0, _) => Some(format!("[{reload_key}] RELOAD")),
            _ => None,
        }
    }

    /// How full the magazine's bar is, from 0 to 1: it fills up as a reload goes on.
    fn fill(&self) -> f32 {
        let magazine = f32::from(self.loaded) / f32::from(self.capacity.max(1));
        match self.reloading {
            Some(progress) => magazine + (1.0 - magazine) * progress,
            None => magazine,
        }
    }
}

fn update(
    time: Res<Time>,
    timeline: Res<LocalTimeline>,
    settings: Res<Settings>,
    device: Res<ActiveGamepad>,
    player: Query<(&Inventory, &SelectedSlot, &LastUse), LocalPlayer>,
    mut counter: Single<&mut Node, (With<Counter>, Without<MagazineBar>)>,
    mut loaded: Single<
        (&mut Text, &mut TextColor, &mut UiTransform),
        (With<Loaded>, Without<Carried>, Without<Label>),
    >,
    mut carried: Single<&mut Text, (With<Carried>, Without<Loaded>, Without<Label>)>,
    mut bar: Single<&mut Node, (With<MagazineBar>, Without<Counter>)>,
    mut label: Single<(&mut ui::GlyphText, &mut TextColor), (With<Label>, Without<Loaded>)>,
    mut shown: Local<Shown>,
) {
    let dt = time.delta_secs();
    shown.time += dt;
    let reading = player
        .single()
        .ok()
        .and_then(|(inventory, selected, last_use)| {
            let gun = inventory.carried(selected.0)?;
            let capacity = gun.item.capacity();
            if gun.item.recovers() {
                let reading = Reading {
                    loaded: gun.loaded,
                    capacity,
                    carried: capacity,
                    recovers: Some(match gun.item {
                        ItemKind::Camera => "CHARGING",
                        _ => "CATCHING BREATH",
                    }),
                    reloading: None,
                };
                return Some((*selected, gun.item, reading));
            }
            let magazine = gun.item.magazine()?;
            let reloading = last_use
                .0
                .filter(|last| last.kind == UseKind::Reload && last.item == Some(gun.item))
                .map(|reload| {
                    let elapsed = (timeline.tick() - reload.tick) as f32;
                    elapsed / reload.duration() as f32
                })
                .filter(|progress| (0.0..1.0).contains(progress));
            Some((
                *selected,
                gun.item,
                Reading {
                    loaded: gun.loaded,
                    capacity,
                    carried: inventory.ammunition().rounds(magazine.ammo),
                    recovers: None,
                    reloading,
                },
            ))
        });
    let display = if reading.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    let bottom = px(MARGIN + hotbar::height(device.0.is_some()) + GAP);
    if counter.display != display || counter.bottom != bottom {
        (counter.display, counter.bottom) = (display, bottom);
    }
    let Some((slot, item, reading)) = reading else {
        shown.loaded = None;
        return;
    };

    // The magazine: a shot knocks it, a reload bounces it in. Another gun just shows.
    match shown.loaded {
        Some((last_slot, last)) if last_slot == slot && last != reading.loaded => {
            let pop = if reading.loaded > last {
                RELOAD_POP
            } else {
                SHOT_POP
            };
            shown.pop = (0.0, pop);
        }
        Some((last_slot, _)) if last_slot == slot => {}
        _ => {
            shown.pop = (POP_DURATION, 0.0);
            shown.carried = f32::from(reading.carried);
        }
    }
    shown.loaded = Some((slot, reading.loaded));
    shown.pop.0 += dt;
    let settled = (shown.pop.0 / POP_DURATION).min(1.0);
    let bounce = shown.pop.1 * (1.0 - settled) * (1.0 - settled);
    let blinking = ops::sin(shown.time * BLINK * core::f32::consts::TAU) > 0.0;
    let (text, color, transform) = &mut *loaded;
    let figure = reading.loaded.to_string();
    if text.0 != figure {
        text.0 = figure;
    }
    let base = match (reading.loaded, blinking) {
        (0, true) => palette::ERROR,
        (0, false) => palette::ERROR.mix(&palette::INK, 0.35),
        _ => palette::TEXT,
    };
    // A bounce flashes the figure, white for a shot, amber for a reload.
    let flash = if shown.pop.1 >= RELOAD_POP {
        palette::ACCENT
    } else {
        Color::WHITE
    };
    color.set_if_neq(TextColor(base.mix(&flash, (1.0 - settled) * 0.8)));
    let scale = Vec2::splat(1.0 + bounce);
    if transform.scale != scale {
        transform.scale = scale;
    }

    // The rounds carried count into the total, rather than jumping to it.
    let target = f32::from(reading.carried);
    let step = COUNT_SPEED * dt;
    shown.carried = if (target - shown.carried).abs() <= step {
        target
    } else {
        shown.carried + step.copysign(target - shown.carried)
    };
    let total = format!("/ {:.0}", shown.carried);
    if carried.0 != total {
        carried.0 = total;
    }

    let fill = percent(100.0 * reading.fill().clamp(0.0, 1.0));
    if bar.width != fill {
        bar.width = fill;
    }

    let reload_key = settings.bindings.label(Action::Reload, device.0);
    let (text, color) = &mut *label;
    let (message, tint) = match reading.warning(&reload_key) {
        Some(warning) => {
            let is_out = reading.loaded == 0 && reading.carried == 0;
            let tint = if is_out {
                palette::ERROR
            } else {
                palette::TEXT
            };
            let is_shown = blinking || reading.reloading.is_some();
            (if is_shown { warning } else { String::new() }, tint)
        }
        None => {
            let name = item.definition().prop.label;
            (name.to_uppercase(), palette::TEXT_MUTED)
        }
    };
    if text.0 != message {
        text.0 = message;
    }
    color.set_if_neq(TextColor(tint));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(loaded: u16, carried: u16, reloading: Option<f32>) -> Reading {
        Reading {
            loaded,
            capacity: 12,
            carried,
            recovers: None,
            reloading,
        }
    }

    #[test]
    fn the_player_is_told_to_reload_or_to_find_rounds() {
        assert_eq!(reading(5, 0, None).warning("R"), None);
        assert_eq!(
            reading(0, 20, None).warning("R").as_deref(),
            Some("[R] RELOAD")
        );
        assert_eq!(reading(0, 0, None).warning("R").as_deref(), Some("NO AMMO"));
        let reloading = reading(0, 20, Some(0.3)).warning("R");
        assert_eq!(reloading.as_deref(), Some("RELOADING"));
        let breath = |loaded| Reading {
            recovers: Some("CATCHING BREATH"),
            ..reading(loaded, 12, None)
        };
        assert!(
            breath(3)
                .warning("R")
                .is_some_and(|told| !told.contains('['))
        );
        assert_eq!(breath(12).warning("R"), None);
    }

    #[test]
    fn the_bar_fills_up_as_the_reload_goes_on() {
        assert_eq!(reading(6, 0, None).fill(), 0.5);
        assert_eq!(reading(6, 20, Some(0.0)).fill(), 0.5);
        assert_eq!(reading(6, 20, Some(0.5)).fill(), 0.75);
        assert_eq!(reading(0, 0, None).fill(), 0.0);
    }
}
