//! The item wheel, for gamepads: while its button is held, the right stick points at a slot, which
//! is taken on release. The left stick still moves: choosing doesn't stop the player. A tap, as in
//! games with a quick bar, just takes the previous slot.

use super::GameState;
use super::hotbar::WantedSlot;
use super::item_icons::ItemIcons;
use super::players::LocalPlayer;
use crate::audio::{PlaySound, SoundEffect};
use crate::gamepad;
use crate::settings::{Action, InputButton, InputButtonSystems, Settings};
use crate::ui::{self, DISPLAY_FONT, palette};
use bevy::math::ops;
use bevy::picking::Pickable;
use bevy::prelude::*;
use core::f32::consts::TAU;
use sukid_shared::inventory::{HotbarSlot, Inventory, SLOT_COUNT};

/// Held longer than this, in seconds, the button opens the wheel: shorter, it's a tap.
const HOLD_TIME: f32 = 0.15;
/// The stick points at a slot when tilted at least this far. Below, the last one stays chosen:
/// the stick may spring back before the button is released.
const POINTING_TILT: f32 = 0.5;
/// The distance of the slots from the center, and their size, in lines of the picture.
const RADIUS: f32 = 96.0;
const SIZE: f32 = 58.0;
const ICON_SIZE: f32 = 48.0;
const LABEL_WIDTH: f32 = 120.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<ItemWheel>();
    app.add_systems(
        PreUpdate,
        // Before the camera turns: the wheel takes the right stick from it.
        choose
            .after(InputButtonSystems)
            .before(super::camera::orbit)
            .run_if(in_state(GameState::Playing)),
    );
    app.add_systems(OnExit(GameState::Playing), close);
    app.add_systems(Update, show.run_if(in_state(GameState::Playing)));
}

#[derive(Resource, Default, Debug)]
pub(super) struct ItemWheel {
    /// For how long the button has been held, in seconds.
    held: Option<f32>,
    pointed: Option<HotbarSlot>,
    is_open: bool,
    /// The right stick doesn't turn the camera from the opening of the wheel until it's back at
    /// rest: the camera mustn't jump if it's still tilted when the wheel closes.
    owns_stick: bool,
}

/// What releasing the button asks for.
#[derive(Debug, PartialEq, Eq)]
enum Choice {
    Previous,
    Slot(HotbarSlot),
}

impl ItemWheel {
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn owns_stick(&self) -> bool {
        self.owns_stick
    }

    /// Advances by a frame of `dt` seconds. `stick` is the tilt of the right stick.
    fn update(
        &mut self,
        just_pressed: bool,
        pressed: bool,
        stick: Vec2,
        dt: f32,
    ) -> Option<Choice> {
        if just_pressed {
            self.held = Some(0.0);
            self.pointed = None;
        }
        let Some(held) = &mut self.held else {
            self.owns_stick &= stick != Vec2::ZERO;
            return None;
        };
        if pressed {
            *held += dt;
            self.is_open = *held >= HOLD_TIME;
            if self.is_open {
                self.owns_stick = true;
                self.pointed = pointed_slot(stick).or(self.pointed);
            }
            return None;
        }
        self.held = None;
        if core::mem::take(&mut self.is_open) {
            self.pointed.map(Choice::Slot)
        } else {
            Some(Choice::Previous)
        }
    }
}

/// Where a slot is on the wheel, from its center, with `y` upwards: the first at the top, the
/// others clockwise.
pub(super) fn direction(slot: HotbarSlot) -> Vec2 {
    let (sin, cos) = ops::sin_cos(slot.index() as f32 / SLOT_COUNT as f32 * TAU);
    Vec2::new(sin, cos)
}

/// The slot closest to where the stick is tilted, if it's tilted enough.
fn pointed_slot(stick: Vec2) -> Option<HotbarSlot> {
    if stick.length() < POINTING_TILT {
        return None;
    }
    HotbarSlot::all().max_by(|a, b| {
        direction(*a)
            .dot(stick)
            .total_cmp(&direction(*b).dot(stick))
    })
}

fn choose(
    time: Res<Time>,
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    gamepads: Query<&Gamepad>,
    mut wheel: ResMut<ItemWheel>,
    mut wanted: ResMut<WantedSlot>,
    mut commands: Commands,
) {
    let bindings = &settings.bindings;
    let before = wheel.pointed;
    let choice = wheel.update(
        bindings.just_pressed(Action::ItemWheel, &buttons),
        bindings.pressed(Action::ItemWheel, &buttons),
        gamepad::stick(
            gamepads.iter(),
            Gamepad::right_stick,
            settings.gameplay.stick_dead_zone,
        ),
        time.delta_secs(),
    );
    if wheel.is_open && wheel.pointed != before {
        commands.trigger(PlaySound::new(SoundEffect::Focus));
    }
    let slot = match choice {
        Some(Choice::Previous) => wanted.0.cycled(-1),
        Some(Choice::Slot(slot)) => slot,
        None => return,
    };
    wanted.set_if_neq(WantedSlot(slot));
}

/// A menu closes the wheel without choosing.
fn close(mut wheel: ResMut<ItemWheel>) {
    *wheel = ItemWheel::default();
}

#[derive(Component)]
struct WheelView;

#[derive(Component, Clone, Copy)]
struct WheelSlot(HotbarSlot);

#[derive(Component, Clone, Copy)]
struct WheelItem(HotbarSlot);

#[derive(Component)]
struct WheelLabel;

fn spawn(icons: &ItemIcons, commands: &mut Commands) {
    let screen = commands
        .spawn((
            Name::new("Item wheel"),
            DespawnOnExit(GameState::Playing),
            WheelView,
            ui::screen(),
            GlobalZIndex(1),
            Pickable::IGNORE,
        ))
        .id();
    // A dot of no size at the center of the picture, which everything is placed around.
    let center = commands
        .spawn((
            ChildOf(screen),
            Node {
                width: px(0),
                height: px(0),
                ..default()
            },
        ))
        .id();
    for slot in HotbarSlot::all() {
        let at = direction(slot) * RADIUS;
        commands.spawn((
            ChildOf(center),
            WheelSlot(slot),
            Node {
                position_type: PositionType::Absolute,
                left: px(at.x - SIZE / 2.0),
                top: px(-at.y - SIZE / 2.0),
                width: px(SIZE),
                height: px(SIZE),
                border: px(2).all(),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            ui::raised(palette::SECONDARY),
            Outline::new(px(1), px(0), Color::BLACK),
            ui::hard_shadow(2.0),
            children![(
                WheelItem(slot),
                ImageNode::new(icons.image()),
                Node {
                    width: px(ICON_SIZE),
                    height: px(ICON_SIZE),
                    ..default()
                },
                Visibility::Hidden,
            )],
        ));
    }
    commands.spawn((
        ChildOf(center),
        Node {
            position_type: PositionType::Absolute,
            left: px(-LABEL_WIDTH / 2.0),
            top: px(-12),
            width: px(LABEL_WIDTH),
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(
            WheelLabel,
            Text::default(),
            TextFont {
                font: DISPLAY_FONT.into(),
                font_size: FontSize::Px(20.0),
                ..default()
            },
            TextColor(palette::TITLE),
            ui::text_shadow(2.0),
        )],
    ));
}

fn show(
    wheel: Res<ItemWheel>,
    wanted: Res<WantedSlot>,
    icons: Res<ItemIcons>,
    player: Query<&Inventory, LocalPlayer>,
    views: Query<Entity, With<WheelView>>,
    mut slots: Query<(
        &WheelSlot,
        &mut BorderColor,
        &mut BackgroundGradient,
        &mut Outline,
    )>,
    mut items: Query<(&WheelItem, &mut ImageNode, &mut Visibility)>,
    mut label: Query<&mut Text, With<WheelLabel>>,
    mut commands: Commands,
) {
    if !wheel.is_open {
        for view in &views {
            commands.entity(view).despawn();
        }
        return;
    }
    if views.is_empty() {
        // Filled on the next frame, once spawned.
        spawn(&icons, &mut commands);
        return;
    }
    let inventory = player.single().ok();
    let item = |slot| inventory.and_then(|inventory| inventory.get(slot));
    let chosen = wheel.pointed.unwrap_or(wanted.0);
    for (view, mut border, mut background, mut outline) in &mut slots {
        let is_chosen = view.0 == chosen;
        let (new_background, new_border) = ui::raised(if is_chosen {
            palette::ACCENT
        } else {
            palette::SECONDARY
        });
        background.set_if_neq(new_background);
        border.set_if_neq(new_border);
        let ring = if is_chosen {
            palette::FOCUS_RING
        } else {
            Color::BLACK
        };
        if outline.color != ring {
            outline.color = ring;
            outline.width = px(if is_chosen { 2 } else { 1 });
        }
    }
    for (slot, mut image, mut visibility) in &mut items {
        let Some(item) = item(slot.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let rect = Some(ItemIcons::rect(item));
        if image.rect != rect {
            image.rect = rect;
        }
    }
    let name = item(chosen).map_or("Empty", |item| item.definition().prop.label);
    for mut text in &mut label {
        if text.0 != name {
            name.clone_into(&mut text.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(index: usize) -> HotbarSlot {
        HotbarSlot::all().nth(index).unwrap()
    }

    #[test]
    fn the_stick_points_at_the_closest_slot() {
        assert_eq!(pointed_slot(Vec2::Y), Some(slot(0)));
        // Clockwise: the second slot is on the upper right, the last on the upper left.
        assert_eq!(pointed_slot(Vec2::new(1.0, 0.2)), Some(slot(1)));
        assert_eq!(pointed_slot(Vec2::new(-1.0, 0.2)), Some(slot(4)));
        for candidate in HotbarSlot::all() {
            assert_eq!(pointed_slot(direction(candidate)), Some(candidate));
        }
        assert_eq!(pointed_slot(Vec2::Y * 0.3), None);
    }

    #[test]
    fn a_tap_takes_the_previous_slot_even_while_looking_around() {
        let mut wheel = ItemWheel::default();
        assert_eq!(wheel.update(true, true, Vec2::X, 0.05), None);
        assert!(!wheel.is_open() && !wheel.owns_stick());
        assert_eq!(
            wheel.update(false, false, Vec2::X, 0.05),
            Some(Choice::Previous)
        );
    }

    #[test]
    fn holding_opens_the_wheel_and_releasing_takes_the_pointed_slot() {
        let mut wheel = ItemWheel::default();
        wheel.update(true, true, Vec2::ZERO, 0.1);
        wheel.update(false, true, Vec2::ZERO, 0.1);
        assert!(wheel.is_open());
        wheel.update(false, true, direction(slot(2)), 0.1);
        // The stick springs back before the release.
        wheel.update(false, true, Vec2::ZERO, 0.1);
        let choice = wheel.update(false, false, Vec2::X, 0.1);
        assert_eq!(choice, Some(Choice::Slot(slot(2))));
        // Still tilted, the stick doesn't turn the camera until it's back at rest.
        assert!(!wheel.is_open() && wheel.owns_stick());
        wheel.update(false, false, Vec2::ZERO, 0.1);
        assert!(!wheel.owns_stick());
    }

    #[test]
    fn a_wheel_closed_without_pointing_changes_nothing() {
        let mut wheel = ItemWheel::default();
        wheel.update(true, true, Vec2::ZERO, 1.0);
        assert_eq!(wheel.update(false, false, Vec2::ZERO, 0.1), None);
    }
}
