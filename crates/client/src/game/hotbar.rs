//! The hotbar, in the bottom right corner: choosing a slot, and showing what they contain. With a
//! gamepad, which has no button per slot, they're laid out as a small wheel there, like the one it
//! picks them with.

use super::GameState;
use super::hud::{Hud, MARGIN};
use super::item_icons::ItemIcons;
use super::item_wheel;
use super::players::LocalPlayer;
use crate::AppState;
use crate::gamepad::ActiveGamepad;
use crate::settings::{Action, InputButton, InputButtonSystems, Settings, WheelNotches};
use crate::ui::{self, DISPLAY_FONT, palette};
use bevy::picking::Pickable;
use bevy::prelude::*;
use sukid_shared::inventory::{HotbarSlot, Inventory, SLOT_COUNT, SelectedSlot};
use sukid_shared::items::ItemKind;

pub(super) const SLOT_SIZE: f32 = 36.0;
const SLOT_GAP: f32 = 3.0;
/// The width of the hotbar.
pub(super) const WIDTH: f32 = SLOT_COUNT as f32 * (SLOT_SIZE + SLOT_GAP) - SLOT_GAP;
/// Leaves room for the button selecting the slot, in a corner.
const ICON_SIZE: f32 = 30.0;
/// The small wheel: the size of its slots, their distance from its center, and the box holding it,
/// whose top corners are left free for the buttons changing slots.
const MINI_SLOT_SIZE: f32 = 28.0;
const MINI_ICON_SIZE: f32 = 24.0;
const MINI_RADIUS: f32 = 36.0;
const MINI_SIZE: Vec2 = Vec2::new(104.0, 96.0);

/// How tall it is, with a gamepad or without: what is over it stands on that.
pub(super) fn height(has_gamepad: bool) -> f32 {
    if has_gamepad { MINI_SIZE.y } else { SLOT_SIZE }
}

/// The slot the player asks for, sent in its inputs.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct WantedSlot(pub HotbarSlot);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<WantedSlot>();
    app.add_systems(OnEnter(AppState::InGame), (forget_wanted_slot, spawn));
    app.add_systems(
        PreUpdate,
        choose_slot
            .after(InputButtonSystems)
            .run_if(in_state(GameState::Playing)),
    );
    app.add_systems(
        Update,
        (update, show_layout).run_if(in_state(AppState::InGame)),
    );
}

/// A new session starts on the first slot.
fn forget_wanted_slot(mut wanted: ResMut<WantedSlot>) {
    *wanted = WantedSlot::default();
}

fn choose_slot(
    buttons: Res<ButtonInput<InputButton>>,
    notches: Res<WheelNotches>,
    settings: Res<Settings>,
    mut wanted: ResMut<WantedSlot>,
) {
    let bindings = &settings.bindings;
    let presses = |action| bindings.presses(action, &buttons, &notches) as i32;
    let steps = presses(Action::NextSlot) - presses(Action::PreviousSlot);
    let mut slot = wanted.0.cycled(steps);
    for candidate in HotbarSlot::all() {
        if bindings.just_pressed(Action::select_slot(candidate), &buttons) {
            slot = candidate;
        }
    }
    wanted.set_if_neq(WantedSlot(slot));
}

#[derive(Component, Clone, Copy)]
struct SlotView(HotbarSlot);

/// The button selecting a slot.
#[derive(Component, Clone, Copy)]
struct SlotKey(HotbarSlot);

/// The picture of the item in a slot, hidden if there is none.
#[derive(Component, Clone, Copy)]
struct SlotItem(HotbarSlot);

/// How many are in a slot, for what stacks.
#[derive(Component, Clone, Copy)]
struct SlotCount(HotbarSlot);

/// Which of the two layouts something belongs to: only the one of the device in use is shown.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Bar,
    Wheel,
}

/// The gamepad button changing slots, shown in a top corner of the small wheel.
#[derive(Component, Clone, Copy)]
struct PadHint(Action);

fn pad_hint(action: Action, left: Val, right: Val) -> impl Bundle {
    (
        PadHint(action),
        Text::default(),
        TextFont::from_font_size(12.0),
        TextColor(palette::TEXT),
        TextLayout::no_wrap(),
        Node {
            position_type: PositionType::Absolute,
            top: px(4),
            left,
            right,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// A slot of either layout, `size` wide, showing what it contains. [`update`] fills it.
fn slot_view(slot: HotbarSlot, size: f32, node: Node) -> impl Bundle {
    (
        SlotView(slot),
        Node {
            width: px(size),
            height: px(size),
            // The line under the chosen one.
            border: px(2).bottom(),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..node
        },
        ui::flat(palette::PLATE, Color::NONE),
        Pickable::IGNORE,
    )
}

fn slot_item(slot: HotbarSlot, size: f32, icons: &ItemIcons) -> impl Bundle {
    (
        SlotItem(slot),
        ImageNode::new(icons.image()),
        Node {
            width: px(size),
            height: px(size),
            ..default()
        },
        Visibility::Hidden,
        Pickable::IGNORE,
    )
}

/// The figure in the corner of a slot under its icon, on the ink of its plate.
fn slot_count(slot: HotbarSlot) -> impl Bundle {
    (
        SlotCount(slot),
        Text::default(),
        TextFont::from_font_size(12.0).with_font(DISPLAY_FONT),
        TextColor(palette::TEXT),
        ui::text_shadow(1.0),
        TextLayout::no_wrap(),
        Node {
            position_type: PositionType::Absolute,
            right: px(3),
            bottom: px(0),
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn spawn(icons: Res<ItemIcons>, mut commands: Commands) {
    spawn_bar(&icons, &mut commands);
    spawn_wheel(&icons, &mut commands);
}

fn spawn_bar(icons: &ItemIcons, commands: &mut Commands) {
    let hotbar = commands
        .spawn((
            Name::new("Hotbar"),
            Hud,
            DespawnOnExit(AppState::InGame),
            Layout::Bar,
            Node {
                position_type: PositionType::Absolute,
                right: px(MARGIN),
                bottom: px(MARGIN),
                column_gap: px(SLOT_GAP),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    for slot in HotbarSlot::all() {
        commands.spawn((
            ChildOf(hotbar),
            slot_view(slot, SLOT_SIZE, Node::default()),
            children![
                slot_item(slot, ICON_SIZE, icons),
                (
                    SlotKey(slot),
                    Text::default(),
                    TextFont::from_font_size(11.0),
                    TextColor(palette::TEXT_MUTED),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(3),
                        top: px(0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ),
                slot_count(slot),
            ],
        ));
    }
}

fn spawn_wheel(icons: &ItemIcons, commands: &mut Commands) {
    let wheel = commands
        .spawn((
            Name::new("Small item wheel"),
            Hud,
            DespawnOnExit(AppState::InGame),
            Layout::Wheel,
            Node {
                position_type: PositionType::Absolute,
                right: px(MARGIN),
                bottom: px(MARGIN),
                width: px(MINI_SIZE.x),
                height: px(MINI_SIZE.y),
                display: Display::None,
                ..default()
            },
            Pickable::IGNORE,
            children![
                pad_hint(Action::ItemWheel, px(4), Val::Auto),
                pad_hint(Action::NextSlot, Val::Auto, px(4)),
            ],
        ))
        .id();
    // The first slot is at the top: the center is that far below the top of the box.
    let center = Vec2::new(MINI_SIZE.x / 2.0, MINI_RADIUS + MINI_SLOT_SIZE / 2.0);
    for slot in HotbarSlot::all() {
        let at = item_wheel::direction(slot) * MINI_RADIUS;
        let node = Node {
            position_type: PositionType::Absolute,
            left: px(center.x + at.x - MINI_SLOT_SIZE / 2.0),
            top: px(center.y - at.y - MINI_SLOT_SIZE / 2.0),
            ..default()
        };
        commands.spawn((
            ChildOf(wheel),
            slot_view(slot, MINI_SLOT_SIZE, node),
            children![slot_item(slot, MINI_ICON_SIZE, icons), slot_count(slot)],
        ));
    }
}

fn show_layout(device: Res<ActiveGamepad>, mut layouts: Query<(&Layout, &mut Node)>) {
    let wanted = match device.0 {
        Some(_) => Layout::Wheel,
        None => Layout::Bar,
    };
    for (layout, mut node) in &mut layouts {
        let display = if *layout == wanted {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

fn update(
    player: Query<(&Inventory, &SelectedSlot), LocalPlayer>,
    settings: Res<Settings>,
    device: Res<ActiveGamepad>,
    mut hints: Query<(&PadHint, &mut Text), Without<SlotKey>>,
    mut counts: Query<(&SlotCount, &mut Text), (Without<SlotKey>, Without<PadHint>)>,
    mut views: Query<(&SlotView, &mut BorderColor, &mut BackgroundColor)>,
    mut keys: Query<(&SlotKey, &mut Text)>,
    mut items: Query<(&SlotItem, &mut ImageNode, &mut Visibility)>,
) {
    let player = player.single().ok();
    for (view, mut border, mut background) in &mut views {
        let is_selected = player.is_some_and(|(_, selected)| selected.0 == view.0);
        highlight_slot(is_selected, &mut border, &mut background);
    }
    for (key, mut text) in &mut keys {
        let label = settings.bindings.label(Action::select_slot(key.0), None);
        if text.0 != label {
            text.0 = label;
        }
    }
    for (hint, mut text) in &mut hints {
        let label = match device.0 {
            Some(style) => settings.bindings.label(hint.0, Some(style)),
            None => String::new(),
        };
        if text.0 != label {
            text.0 = label;
        }
    }
    for (slot, mut text) in &mut counts {
        let carried = player.and_then(|(inventory, _)| inventory.carried(slot.0));
        let count = (carried.filter(|carried| carried.item.stacks()))
            .map_or(String::new(), |stack| stack.loaded.to_string());
        if text.0 != count {
            text.0 = count;
        }
    }
    for (slot, mut image, mut visibility) in &mut items {
        let item = player.and_then(|(inventory, _)| inventory.get(slot.0));
        show_item(item, &mut image, &mut visibility);
    }
}

/// Lights up a slot if it's the chosen one, underlined in amber: in the hotbar as on the wheels.
/// Only writes what changes, for change detection.
pub(super) fn highlight_slot(
    is_chosen: bool,
    border: &mut Mut<BorderColor>,
    background: &mut Mut<BackgroundColor>,
) {
    let (fill, line) = if is_chosen {
        (palette::CHOSEN, palette::ACCENT)
    } else {
        (palette::PLATE, Color::NONE)
    };
    let (new_background, new_border) = ui::flat(fill, line);
    background.set_if_neq(new_background);
    border.set_if_neq(new_border);
}

/// Shows the icon of what a slot contains, or nothing.
pub(super) fn show_item(
    item: Option<ItemKind>,
    image: &mut Mut<ImageNode>,
    visibility: &mut Mut<Visibility>,
) {
    let Some(item) = item else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    visibility.set_if_neq(Visibility::Inherited);
    let rect = Some(ItemIcons::rect(item));
    if image.rect != rect {
        image.rect = rect;
    }
}
