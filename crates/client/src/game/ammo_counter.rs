//! The ammunition counter, in the top right corner while a gun is in hand: the rounds in its
//! magazine in big figures, the rounds carried next to them, and a bar for the magazine that fills
//! back up as the gun is reloaded.
//!
//! In the style of the time, it's alive: a shot knocks the figure, a reload makes it bounce in, an
//! empty magazine turns it red and blinks, and rounds picked up count up into the total. It shows
//! the predicted state of the local player, so it follows the trigger at once.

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
const LOADED_SIZE: f32 = 30.0;
const CARRIED_SIZE: f32 = 17.0;
/// How long a change bounces, in seconds, and how much bigger it starts.
const POP_DURATION: f32 = 0.18;
const SHOT_POP: f32 = 0.2;
const RELOAD_POP: f32 = 0.45;
/// Rounds picked up or loaded count into the total this fast, in rounds per second.
const COUNT_SPEED: f32 = 90.0;
/// How fast warnings blink, in blinks per second.
const BLINK: f32 = 2.5;
/// Where it sits, in lines: under the stats line, out of the way of the hotbar, which a narrow
/// window brings close to the corners.
const TOP: f32 = 30.0;
const RIGHT: f32 = 10.0;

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

/// What the player should do: reload, find rounds.
#[derive(Component)]
struct Warning;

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
        DespawnOnExit(AppState::InGame),
        Counter,
        Node {
            position_type: PositionType::Absolute,
            right: px(RIGHT),
            top: px(TOP),
            // The warning under the box.
            flex_direction: FlexDirection::ColumnReverse,
            align_items: AlignItems::End,
            row_gap: px(3),
            display: Display::None,
            ..default()
        },
        Pickable::IGNORE,
        children![
            (
                Warning,
                Text::default(),
                ui::GlyphText::default(),
                TextFont::from_font_size(12.0),
                TextColor(palette::TITLE),
                TextLayout::no_wrap(),
            ),
            (
                Node {
                    flex_direction: FlexDirection::Column,
                    min_width: px(96),
                    padding: UiRect::new(px(10), px(10), px(2), px(6)),
                    border: px(2).all(),
                    row_gap: px(3),
                    ..default()
                },
                ui::raised(palette::SECONDARY),
                Outline::new(px(1), px(0), Color::BLACK),
                ui::hard_shadow(3.0),
                children![
                    (
                        Node {
                            align_items: AlignItems::Baseline,
                            justify_content: JustifyContent::End,
                            column_gap: px(6),
                            ..default()
                        },
                        children![
                            (
                                Loaded,
                                Text::default(),
                                TextFont::from_font_size(LOADED_SIZE).with_font(DISPLAY_FONT),
                                TextColor(palette::TEXT),
                                ui::text_shadow(2.0),
                                UiTransform::default(),
                            ),
                            (
                                Carried,
                                Text::default(),
                                TextFont::from_font_size(CARRIED_SIZE).with_font(DISPLAY_FONT),
                                TextColor(palette::TEXT_MUTED),
                                ui::text_shadow(1.0),
                            ),
                        ],
                    ),
                    (
                        Node {
                            height: px(7),
                            padding: px(1).all(),
                            border: px(1).all(),
                            ..default()
                        },
                        ui::sunken(palette::FIELD),
                        children![(
                            MagazineBar,
                            Node {
                                height: percent(100),
                                ..default()
                            },
                            ui::raised(palette::ACCENT).0,
                        )],
                    ),
                ],
            ),
        ],
    ));
}

/// What the counter shows of a gun, or of a throat's breath.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reading {
    loaded: u16,
    capacity: u16,
    carried: u16,
    /// Whether it fills up by itself: a breath, not rounds.
    breath: bool,
    /// How far a reload went, if one is going on.
    reloading: Option<f32>,
}

impl Reading {
    /// What the player should be told.
    fn warning(&self, reload_key: &str) -> Option<String> {
        if self.breath {
            return (self.loaded < self.capacity).then(|| "CATCHING BREATH".to_owned());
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
        (With<Loaded>, Without<Carried>, Without<Warning>),
    >,
    mut carried: Single<&mut Text, (With<Carried>, Without<Loaded>, Without<Warning>)>,
    mut bar: Single<&mut Node, (With<MagazineBar>, Without<Counter>)>,
    mut warning: Single<(&mut ui::GlyphText, &mut TextColor), (With<Warning>, Without<Loaded>)>,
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
            if gun.item == ItemKind::Throat {
                let reading = Reading {
                    loaded: gun.loaded,
                    capacity,
                    carried: capacity,
                    breath: true,
                    reloading: None,
                };
                return Some((*selected, reading));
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
                Reading {
                    loaded: gun.loaded,
                    capacity,
                    carried: inventory.ammunition().rounds(magazine.ammo),
                    breath: false,
                    reloading,
                },
            ))
        });
    let display = if reading.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if counter.display != display {
        counter.display = display;
    }
    let Some((slot, reading)) = reading else {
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
        (0, false) => palette::ERROR.mix(&palette::BACKGROUND, 0.35),
        _ => palette::TEXT,
    };
    // A bounce flashes the figure, white for a shot, gold for a reload.
    let flash = if shown.pop.1 >= RELOAD_POP {
        palette::TITLE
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
    let (text, color) = &mut *warning;
    let message = reading
        .warning(&reload_key)
        .filter(|_| blinking || reading.reloading.is_some())
        .unwrap_or_default();
    if text.0 != message {
        text.0 = message;
    }
    let tint = if reading.loaded == 0 && reading.carried == 0 {
        palette::ERROR
    } else {
        palette::TITLE
    };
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
            breath: false,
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
            breath: true,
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
