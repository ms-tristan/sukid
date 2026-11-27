//! The hotbar: choosing a slot, and showing what they contain.

use super::GameState;
use super::item_icons::ItemIcons;
use super::players::LocalPlayer;
use crate::AppState;
use crate::gamepad::ActiveGamepad;
use crate::settings::{Action, InputButton, InputButtonSystems, Settings, WheelNotches};
use crate::ui::{self, palette};
use bevy::picking::Pickable;
use bevy::prelude::*;
use sukid_shared::inventory::{HotbarSlot, Inventory, SLOT_COUNT, SelectedSlot};

pub(super) const SLOT_SIZE: f32 = 40.0;
const SLOT_GAP: f32 = 5.0;
/// The width of the hotbar, centered at the bottom of the screen.
pub(super) const WIDTH: f32 = SLOT_COUNT as f32 * (SLOT_SIZE + SLOT_GAP) - SLOT_GAP;
/// Leaves room for the button selecting the slot, in a corner.
const ICON_SIZE: f32 = 32.0;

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
    app.add_systems(Update, update.run_if(in_state(AppState::InGame)));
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

/// The gamepad button changing slots, shown above an end of the hotbar while a gamepad is used.
#[derive(Component, Clone, Copy)]
struct PadHint(Action);

fn pad_hint(action: Action, left: Val, right: Val) -> impl Bundle {
    (
        PadHint(action),
        Text::default(),
        TextFont::from_font_size(12.0),
        TextColor(palette::TITLE),
        ui::text_shadow(1.0),
        TextLayout::no_wrap(),
        Node {
            position_type: PositionType::Absolute,
            top: px(-18),
            left,
            right,
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn spawn(icons: Res<ItemIcons>, mut commands: Commands) {
    let hotbar = commands
        .spawn((
            Name::new("Hotbar"),
            DespawnOnExit(AppState::InGame),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(10),
                width: percent(100),
                justify_content: JustifyContent::Center,
                column_gap: px(SLOT_GAP),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    for slot in HotbarSlot::all() {
        let mut view = commands.spawn((
            ChildOf(hotbar),
            SlotView(slot),
            Node {
                width: px(SLOT_SIZE),
                height: px(SLOT_SIZE),
                border: px(2).all(),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            ui::raised(palette::SECONDARY),
            Outline::new(px(1), px(0), Color::BLACK),
            ui::hard_shadow(2.0),
            Pickable::IGNORE,
            children![
                (
                    SlotItem(slot),
                    ImageNode::new(icons.image()),
                    Node {
                        width: px(ICON_SIZE),
                        height: px(ICON_SIZE),
                        ..default()
                    },
                    Visibility::Hidden,
                    Pickable::IGNORE,
                ),
                (
                    SlotKey(slot),
                    Text::default(),
                    TextFont::from_font_size(11.0),
                    TextColor(palette::TEXT),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(2),
                        top: px(0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ),
            ],
        ));
        if slot.index() == 0 {
            view.with_child(pad_hint(Action::ItemWheel, px(0), Val::Auto));
        } else if slot.index() == SLOT_COUNT - 1 {
            view.with_child(pad_hint(Action::NextSlot, Val::Auto, px(0)));
        }
    }
}

fn update(
    player: Query<(&Inventory, &SelectedSlot), LocalPlayer>,
    settings: Res<Settings>,
    device: Res<ActiveGamepad>,
    mut hints: Query<(&PadHint, &mut Text), Without<SlotKey>>,
    mut views: Query<(
        &SlotView,
        &mut BorderColor,
        &mut BackgroundGradient,
        &mut Outline,
    )>,
    mut keys: Query<(&SlotKey, &mut Text)>,
    mut items: Query<(&SlotItem, &mut ImageNode, &mut Visibility)>,
) {
    let player = player.single().ok();
    for (view, mut border, mut background, mut outline) in &mut views {
        let is_selected = player.is_some_and(|(_, selected)| selected.0 == view.0);
        // The selected slot lights up, ringed in yellow.
        let (new_background, new_border) = if is_selected {
            ui::raised(palette::ACCENT)
        } else {
            ui::raised(palette::SECONDARY)
        };
        background.set_if_neq(new_background);
        border.set_if_neq(new_border);
        let ring = if is_selected {
            palette::FOCUS_RING
        } else {
            Color::BLACK
        };
        if outline.color != ring {
            outline.color = ring;
            outline.width = px(if is_selected { 2 } else { 1 });
        }
    }
    for (key, mut text) in &mut keys {
        // A gamepad has no button per slot.
        let label = match device.0 {
            Some(_) => String::new(),
            None => settings.bindings.label(Action::select_slot(key.0), None),
        };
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
    for (slot, mut image, mut visibility) in &mut items {
        let Some(item) = player.and_then(|(inventory, _)| inventory.get(slot.0)) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let rect = Some(ItemIcons::rect(item));
        if image.rect != rect {
            image.rect = rect;
        }
    }
}
