//! The crosshair, and what the player can do with what is under it.

use super::GameState;
use super::aiming::Target;
use super::players::LocalPlayer;
use crate::settings::{Action, Settings};
use crate::ui::{self, palette};
use bevy::picking::Pickable;
use bevy::prelude::*;
use sukid_shared::inventory::{Inventory, SelectedSlot};

const SIZE: f32 = 6.0;
/// How far on the right of the crosshair the prompt is, in pixels: the player is on its left.
const PROMPT_OFFSET: f32 = 22.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(GameState::Playing), spawn);
    app.add_systems(Update, update.run_if(in_state(GameState::Playing)));
}

#[derive(Component)]
struct Crosshair;

#[derive(Component)]
struct Prompt;

fn spawn(mut commands: Commands) {
    commands.spawn((
        Name::new("Crosshair"),
        DespawnOnExit(GameState::Playing),
        ui::screen(),
        Pickable::IGNORE,
        children![(
            // A dot of no size, for the crosshair to be centered whatever the prompt says.
            Node {
                width: px(0),
                height: px(0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            children![
                (
                    Crosshair,
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(SIZE),
                        height: px(SIZE),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(palette::TEXT),
                    Outline::new(px(1), px(0), palette::OVERLAY),
                ),
                (
                    Prompt,
                    Text::default(),
                    TextFont::from_font_size(16.0),
                    TextColor(palette::TEXT),
                    // Readable on bright and dark backgrounds alike.
                    TextShadow {
                        offset: Vec2::splat(1.5),
                        color: palette::BACKGROUND,
                    },
                    TextLayout::no_wrap(),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(PROMPT_OFFSET),
                        top: px(-10),
                        ..default()
                    },
                ),
            ],
        )],
    ));
}

fn update(
    target: Res<Target>,
    settings: Res<Settings>,
    player: Query<(&Inventory, &SelectedSlot), LocalPlayer>,
    mut crosshair: Single<&mut BackgroundColor, With<Crosshair>>,
    mut prompt: Single<&mut Text, With<Prompt>>,
) {
    let hands = player.single().map(Hands::of).unwrap_or_default();
    let color = match *target {
        Target::Nothing => palette::TEXT,
        Target::Prop(_) => palette::FOCUS_RING,
        Target::Grabbing => palette::ACCENT_HOVERED,
    };
    crosshair.set_if_neq(BackgroundColor(color));
    let text = describe(*target, hands, &settings);
    if prompt.0 != text {
        prompt.0 = text;
    }
}

/// What the player can do with its hands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hands {
    are_empty: bool,
    inventory_is_full: bool,
}

impl Hands {
    fn of((inventory, selected): (&Inventory, &SelectedSlot)) -> Self {
        Self {
            are_empty: inventory.get(selected.0).is_none(),
            inventory_is_full: inventory.free_slot(selected.0).is_none(),
        }
    }
}

fn describe(target: Target, hands: Hands, settings: &Settings) -> String {
    let Target::Prop(hit) = target else {
        return String::new();
    };
    let definition = hit.kind.definition();
    let mut lines = vec![format!("{} ({} kg)", definition.label, definition.mass)];
    if hit.kind.item().is_some() {
        lines.push(if hands.inventory_is_full {
            "Inventory full".to_owned()
        } else {
            format!("[{}] Pick up", settings.bindings.label(Action::PickUp))
        });
    }
    if hands.are_empty {
        lines.push(format!(
            "[{}] Hold to drag",
            settings.bindings.label(Action::Use)
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::items::ItemKind;
    use sukid_shared::props::{PropHit, PropKind};

    fn prompt(kind: PropKind, are_empty: bool, inventory_is_full: bool) -> String {
        let hit = PropHit {
            entity: Entity::PLACEHOLDER,
            kind,
            distance: 1.0,
        };
        let hands = Hands {
            are_empty,
            inventory_is_full,
        };
        describe(Target::Prop(hit), hands, &Settings::default())
    }

    #[test]
    fn prompts_tell_what_is_possible() {
        assert_eq!(
            prompt(PropKind::Crate, true, false),
            "Crate (18 kg)\n[Left click] Hold to drag"
        );
        assert_eq!(prompt(PropKind::Crate, false, false), "Crate (18 kg)");
        let bat = PropKind::Item(ItemKind::Bat);
        assert_eq!(
            prompt(bat, true, false),
            "Bat (1.5 kg)\n[E] Pick up\n[Left click] Hold to drag"
        );
        assert_eq!(prompt(bat, false, true), "Bat (1.5 kg)\nInventory full");
        let nothing = describe(Target::Nothing, Hands::default(), &Settings::default());
        assert_eq!(nothing, "");
    }
}
