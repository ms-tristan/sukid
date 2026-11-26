//! The hotbar: choosing a slot, and showing what they contain.

use super::GameState;
use super::item_icons::ItemIcons;
use super::players::LocalPlayer;
use crate::AppState;
use crate::settings::{Action, InputButton, InputButtonSystems, Settings, WheelNotches};
use crate::ui::palette;
use bevy::picking::Pickable;
use bevy::prelude::*;
use sukid_shared::inventory::{HotbarSlot, Inventory, SelectedSlot};

const SLOT_SIZE: f32 = 76.0;
/// Leaves room for the button selecting the slot, in a corner.
const ICON_SIZE: f32 = 62.0;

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

fn spawn(icons: Res<ItemIcons>, mut commands: Commands) {
    let hotbar = commands
        .spawn((
            Name::new("Hotbar"),
            DespawnOnExit(AppState::InGame),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(16),
                width: percent(100),
                justify_content: JustifyContent::Center,
                column_gap: px(8),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    for slot in HotbarSlot::all() {
        commands.spawn((
            ChildOf(hotbar),
            SlotView(slot),
            Node {
                width: px(SLOT_SIZE),
                height: px(SLOT_SIZE),
                border: px(2).all(),
                border_radius: BorderRadius::all(px(8)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(palette::OVERLAY),
            BorderColor::all(palette::BORDER),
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
                    TextFont::from_font_size(12.0),
                    TextColor(palette::TEXT_MUTED),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(6),
                        top: px(3),
                        ..default()
                    },
                    Pickable::IGNORE,
                ),
            ],
        ));
    }
}

fn update(
    player: Query<(&Inventory, &SelectedSlot), LocalPlayer>,
    settings: Res<Settings>,
    mut views: Query<(&SlotView, &mut BorderColor, &mut BackgroundColor)>,
    mut keys: Query<(&SlotKey, &mut Text)>,
    mut items: Query<(&SlotItem, &mut ImageNode, &mut Visibility)>,
) {
    let player = player.single().ok();
    for (view, mut border, mut background) in &mut views {
        let is_selected = player.is_some_and(|(_, selected)| selected.0 == view.0);
        let (border_color, background_color) = if is_selected {
            (palette::FOCUS_RING, palette::SECONDARY)
        } else {
            (palette::BORDER, palette::OVERLAY)
        };
        border.set_if_neq(BorderColor::all(border_color));
        background.set_if_neq(BackgroundColor(background_color));
    }
    for (key, mut text) in &mut keys {
        let label = settings.bindings.label(Action::select_slot(key.0));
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
