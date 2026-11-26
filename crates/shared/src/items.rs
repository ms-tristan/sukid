//! Items: the props players can carry in their inventory and use.
//!
//! Adding an item is adding an [`ItemKind`] and its [`ItemDefinition`] (and its model on the
//! client). Using it is simulated here, so that the client predicts its own uses; the effect on the
//! world is applied by the server alone.

use crate::aim::Aim;
use crate::inventory::{Inventory, SelectedSlot, select_slots};
use crate::life::Life;
use crate::player::PlayerMovementSystems;
use crate::props::{PropDefinition, PropShape};
use crate::protocol::{Actions, PlayerInput};
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;
use lightyear::prelude::{LocalTimeline, Tick};
use serde::{Deserialize, Serialize};

/// The system set selecting and using items, to order gameplay systems relative to it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemSystems;

/// Selects and uses items according to the players' inputs, every fixed tick.
pub struct ItemPlugin;

impl Plugin for ItemPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(FixedUpdate, ItemSystems.before(PlayerMovementSystems));
        app.add_systems(
            FixedUpdate,
            (select_slots, use_items).chain().in_set(ItemSystems),
        );
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum ItemKind {
    Bat,
    Hammer,
    Blaster,
}

/// What an item is, as a prop lying in the world and in a player's hands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemDefinition {
    pub prop: PropDefinition,
    pub usage: ItemUsage,
}

/// What using an item does: it hits the first prop or player it reaches in the aimed direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemUsage {
    pub style: UseStyle,
    /// How far from the player's eyes it reaches, in meters.
    pub range: f32,
    /// How close to the aimed line a prop has to be, in meters.
    pub radius: f32,
    /// How hard it hits, in newton-seconds: what it adds to a prop's speed depends on its weight.
    pub impulse: f32,
    /// How much it hurts a player, in health points.
    pub damage: f32,
    /// Ticks before the player can use an item again.
    pub cooldown: u32,
}

/// How an item is used, which decides how it looks and sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseStyle {
    /// Swung like a club.
    Swing,
    /// Fires at whatever is aimed at.
    Shot,
}

impl ItemKind {
    /// Every item.
    pub const ALL: [Self; 3] = [Self::Bat, Self::Hammer, Self::Blaster];

    pub const fn definition(self) -> ItemDefinition {
        match self {
            Self::Bat => ItemDefinition {
                prop: PropDefinition {
                    label: "Bat",
                    // Not a cylinder: such a thin one rolls around forever.
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.12, 0.9, 0.12),
                    },
                    mass: 1.5,
                    friction: 0.6,
                    restitution: 0.3,
                },
                usage: ItemUsage {
                    style: UseStyle::Swing,
                    range: 2.6,
                    radius: 0.3,
                    impulse: 120.0,
                    damage: 25.0,
                    cooldown: 28,
                },
            },
            Self::Hammer => ItemDefinition {
                prop: PropDefinition {
                    label: "Hammer",
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.36, 1.0, 0.18),
                    },
                    mass: 6.0,
                    friction: 0.8,
                    restitution: 0.1,
                },
                usage: ItemUsage {
                    style: UseStyle::Swing,
                    range: 2.6,
                    radius: 0.3,
                    impulse: 600.0,
                    damage: 45.0,
                    cooldown: 64,
                },
            },
            Self::Blaster => ItemDefinition {
                prop: PropDefinition {
                    label: "Blaster",
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.12, 0.3, 0.6),
                    },
                    mass: 2.5,
                    friction: 0.6,
                    restitution: 0.2,
                },
                usage: ItemUsage {
                    style: UseStyle::Shot,
                    range: 60.0,
                    radius: 0.0,
                    impulse: 60.0,
                    damage: 20.0,
                    cooldown: 12,
                },
            },
        }
    }
}

/// The last time a player used an item, if it ever did.
///
/// It's enough to enforce cooldowns and to show the use to everyone, and it only changes (and so is
/// only sent) when an item is used.
#[derive(
    Component,
    Serialize,
    Deserialize,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Reflect,
    Deref,
    DerefMut,
)]
pub struct LastUse(pub Option<ItemUse>);

/// A single use of an item.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub struct ItemUse {
    pub item: ItemKind,
    pub tick: Tick,
    /// Where the player was aiming.
    pub aim: Aim,
}

impl LastUse {
    /// A use happens at once: it's shown when the interpolation timeline reaches it, in step with
    /// the interpolated position of the player.
    pub(crate) fn interpolate(start: Self, end: Self, t: f32) -> Self {
        if t < 1.0 { start } else { end }
    }

    /// The use that starts on `tick` when a player holds the use button, or `None` while the last
    /// item used is cooling down. Holding the button uses the item repeatedly.
    fn next(&self, item: ItemKind, aim: Aim, tick: Tick) -> Option<ItemUse> {
        let ready = self.0.is_none_or(|last| {
            let elapsed = i64::from(tick - last.tick);
            elapsed >= i64::from(last.item.definition().usage.cooldown)
        });
        ready.then_some(ItemUse { item, tick, aim })
    }
}

fn use_items(
    timeline: Res<LocalTimeline>,
    mut players: Query<(
        &ActionState<PlayerInput>,
        &Inventory,
        &SelectedSlot,
        &mut LastUse,
        Option<&Life>,
    )>,
) {
    for (input, inventory, selected, mut last_use, life) in &mut players {
        let alive = life.is_none_or(Life::is_alive);
        if !alive || !input.0.actions().contains(Actions::USE) {
            continue;
        }
        let Some(item) = inventory.get(selected.0) else {
            continue; // Empty hands grab props instead.
        };
        if let Some(item_use) = last_use.next(item, input.0.aim(), timeline.tick()) {
            last_use.0 = Some(item_use);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_wait_for_the_cooldown() {
        let aim = Aim::default();
        let cooldown = ItemKind::Hammer.definition().usage.cooldown;
        let mut last_use = LastUse::default();
        let start = Tick(1_000);
        let first = last_use.next(ItemKind::Hammer, aim, start);
        assert!(first.is_some());
        last_use.0 = first;
        let almost = start + (cooldown as i32 - 1);
        assert_eq!(last_use.next(ItemKind::Hammer, aim, almost), None);
        // Switching to a faster item doesn't skip the cooldown.
        assert_eq!(last_use.next(ItemKind::Blaster, aim, almost), None);
        let ready = start + cooldown as i32;
        assert!(last_use.next(ItemKind::Blaster, aim, ready).is_some());
    }

    #[test]
    fn definitions_are_usable() {
        for item in ItemKind::ALL {
            let ItemDefinition { prop, usage } = item.definition();
            assert!(prop.mass > 0.0, "{}", prop.label);
            assert!(usage.range > 0.0, "{}", prop.label);
            assert!(usage.radius >= 0.0, "{}", prop.label);
            assert!(usage.impulse > 0.0, "{}", prop.label);
            assert!(usage.damage > 0.0, "{}", prop.label);
            assert!(usage.cooldown > 0, "{}", prop.label);
        }
    }

    #[test]
    fn uses_show_at_the_end_of_interpolation() {
        let start = LastUse::default();
        let end = LastUse(start.next(ItemKind::Bat, Aim::default(), Tick(1)));
        assert_eq!(LastUse::interpolate(start, end, 0.99), start);
        assert_eq!(LastUse::interpolate(start, end, 1.0), end);
    }
}
