//! Items: the props players can carry in their inventory and use.
//!
//! Adding an item is adding an [`ItemKind`] and its [`ItemDefinition`] (and its model on the
//! client). Using it is simulated here, so that the client predicts its own uses; the effect on the
//! world is applied by the server alone.
//!
//! Guns fire the rounds of their magazine ([`Magazine`]), and are reloaded from the rounds their
//! player carries (see [`crate::inventory::Ammunition`]). Firing, reloading and the rounds they use
//! are predicted like the rest: both sides run this code, from the same inputs.
//!
//! Whatever a player holds, or its bare hands, also strikes (see [`blow`]).
//!
//! A can of spray paint holds [`paint::CAN`] splats (see [`crate::paint`]), and is never refilled.

use crate::aim::Aim;
use crate::inventory::{Carried, Inventory, SelectedSlot, select_slots};
use crate::life::Life;
use crate::paint::{self, Paint};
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
            (select_slots, finish_reloads, catch_breath, use_items)
                .chain()
                .in_set(ItemSystems),
        );
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum ItemKind {
    Bat,
    Hammer,
    Pistol,
    /// An automatic rifle.
    Rifle,
    /// A can of spray paint, of one colour.
    Spray(Paint),
    /// The Listener's, which still screams.
    Throat,
    /// A piece of a robot's works, out of a zombie's body (see [`Salvage`]): what the merchant takes for
    /// money. All those a player has are one stack, however many.
    Part,
    /// A photographer's, whose flash dazzles whoever has eyes.
    Camera,
    /// Lights the way of who has one, in hand or hung on their chest (see [`Self::toggles`]).
    Flashlight,
}

/// What is left in an item lying in the world: the rounds in a gun, the paint in a can, how many parts a pile is
/// of. One without it is new (see [`crate::inventory::Carried`]).
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[component(immutable)]
pub struct Loaded(pub u16);

/// A body with a part left in it, and how far players holding the pick-up button on it have got it out, from 0
/// to 1. On its root.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct Salvage(pub f32);

impl Salvage {
    /// How many pulls get the part out, each of them heard.
    pub const PULLS: f32 = 5.0;
}

/// A throat's breath: it spends it all in a scream, and catches a point of it again each second that
/// someone carries it.
pub const BREATH: u16 = 25;
/// The same of a camera's flash: how long its capacitor takes to charge, in seconds.
pub const FLASH: u16 = 6;
const BREATH_TICKS: u32 = 64;
/// How far from the middle of what a camera sees its flash dazzles, as the cosine of the angle.
pub const FLASH_CONE: f32 = 0.8;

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
    /// Whether holding the button uses it again and again (a club, an automatic rifle). Otherwise
    /// each use takes a new press (a pistol).
    pub repeats: bool,
    /// What a gun fires; `None` for what never runs out.
    pub magazine: Option<Magazine>,
}

/// How an item is used, which decides how it looks and sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseStyle {
    /// Swung like a club.
    Swing,
    /// Fires at whatever is aimed at.
    Shot,
    /// Paints whatever is aimed at.
    Spray,
    /// Screams: it touches nothing, but creatures hear it.
    Scream,
    /// Flashes: it touches nothing, but dazzles the creatures it is aimed at.
    Flash,
    /// Turned on and off: it does nothing else.
    Switch,
}

/// The magazine of a gun: what it's loaded with, how much it holds, how long it takes to reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Magazine {
    pub ammo: AmmoKind,
    /// In rounds.
    pub capacity: u8,
    /// In ticks: the rounds go in at the end.
    pub reload: u32,
}

/// The kinds of rounds guns fire. Each gun takes one; players carry some of each.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum AmmoKind {
    Pistol,
    Rifle,
}

impl AmmoKind {
    pub const ALL: [Self; 2] = [Self::Pistol, Self::Rifle];

    /// The most rounds of the kind a player carries, besides those in its guns.
    pub const fn max_carried(self) -> u16 {
        match self {
            Self::Pistol => 96,
            Self::Rifle => 240,
        }
    }
}

impl ItemKind {
    /// Every item.
    pub const ALL: [Self; 14] = [
        Self::Bat,
        Self::Hammer,
        Self::Pistol,
        Self::Rifle,
        Self::Spray(Paint::Red),
        Self::Spray(Paint::Yellow),
        Self::Spray(Paint::Green),
        Self::Spray(Paint::Blue),
        Self::Spray(Paint::White),
        Self::Spray(Paint::Black),
        Self::Throat,
        Self::Part,
        Self::Camera,
        Self::Flashlight,
    ];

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
                    repeats: true,
                    magazine: None,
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
                    repeats: true,
                    magazine: None,
                },
            },
            Self::Pistol => ItemDefinition {
                prop: PropDefinition {
                    label: "Pistol",
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.06, 0.16, 0.24),
                    },
                    mass: 1.0,
                    friction: 0.6,
                    restitution: 0.2,
                },
                usage: ItemUsage {
                    style: UseStyle::Shot,
                    range: 60.0,
                    radius: 0.0,
                    impulse: 60.0,
                    damage: 20.0,
                    cooldown: 10,
                    repeats: false,
                    magazine: Some(Magazine {
                        ammo: AmmoKind::Pistol,
                        capacity: 12,
                        reload: 72,
                    }),
                },
            },
            Self::Rifle => ItemDefinition {
                prop: PropDefinition {
                    label: "Rifle",
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.07, 0.24, 0.92),
                    },
                    mass: 3.5,
                    friction: 0.6,
                    restitution: 0.15,
                },
                usage: ItemUsage {
                    style: UseStyle::Shot,
                    range: 80.0,
                    radius: 0.0,
                    impulse: 45.0,
                    damage: 14.0,
                    // About 640 rounds a minute.
                    cooldown: 6,
                    repeats: true,
                    magazine: Some(Magazine {
                        ammo: AmmoKind::Rifle,
                        capacity: 30,
                        reload: 104,
                    }),
                },
            },
            Self::Spray(paint) => ItemDefinition {
                prop: PropDefinition {
                    label: paint.label(),
                    // Not a cylinder: it would roll around forever.
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.08, 0.2, 0.08),
                    },
                    mass: 0.6,
                    friction: 0.6,
                    restitution: 0.3,
                },
                usage: ItemUsage {
                    style: UseStyle::Spray,
                    range: paint::REACH,
                    radius: 0.0,
                    impulse: 0.0,
                    damage: 0.0,
                    // Sixteen splats a second.
                    cooldown: 4,
                    repeats: true,
                    magazine: None,
                },
            },
            Self::Throat => ItemDefinition {
                prop: PropDefinition {
                    label: "Listener's Throat",
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.15, 0.15, 0.36),
                    },
                    mass: 1.5,
                    friction: 0.8,
                    restitution: 0.1,
                },
                usage: ItemUsage {
                    style: UseStyle::Scream,
                    range: 0.0,
                    radius: 0.0,
                    impulse: 0.0,
                    damage: 0.0,
                    cooldown: 64,
                    repeats: false,
                    magazine: None,
                },
            },
            Self::Part => ItemDefinition {
                prop: PropDefinition {
                    label: "Robot Part",
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.16, 0.14, 0.2),
                    },
                    mass: 0.8,
                    friction: 0.8,
                    restitution: 0.1,
                },
                // Good for nothing but to be paid with: a fist closed on it.
                usage: ItemUsage {
                    style: UseStyle::Swing,
                    range: 2.0,
                    radius: 0.3,
                    impulse: 90.0,
                    damage: 16.0,
                    cooldown: 30,
                    repeats: true,
                    magazine: None,
                },
            },
            Self::Camera => ItemDefinition {
                prop: PropDefinition {
                    label: "Camera",
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.17, 0.2, 0.13),
                    },
                    mass: 1.2,
                    friction: 0.8,
                    restitution: 0.1,
                },
                usage: ItemUsage {
                    style: UseStyle::Flash,
                    range: 11.0,
                    radius: 0.0,
                    impulse: 0.0,
                    damage: 0.0,
                    cooldown: 32,
                    repeats: false,
                    magazine: None,
                },
            },
            Self::Flashlight => ItemDefinition {
                prop: PropDefinition {
                    label: "Flashlight",
                    shape: PropShape::Cuboid {
                        size: Vec3::new(0.11, 0.11, 0.26),
                    },
                    mass: 0.9,
                    friction: 0.6,
                    restitution: 0.1,
                },
                usage: ItemUsage {
                    style: UseStyle::Switch,
                    // How far it lights.
                    range: 24.0,
                    radius: 0.0,
                    impulse: 0.0,
                    damage: 0.0,
                    cooldown: 12,
                    repeats: false,
                    magazine: None,
                },
            },
        }
    }

    /// What it fires, if it's a gun.
    pub const fn magazine(self) -> Option<Magazine> {
        self.definition().usage.magazine
    }

    /// Whether all those a player has are in one slot, however many: [`crate::inventory::Carried::loaded`] is how
    /// many then.
    pub const fn stacks(self) -> bool {
        matches!(self, Self::Part)
    }

    /// Whether what it spends comes back by itself: a throat's breath, a flash's charge.
    pub const fn recovers(self) -> bool {
        matches!(self, Self::Throat | Self::Camera)
    }

    /// Whether using it turns it on, then off again: [`crate::inventory::Carried::loaded`] is 1 while it is on.
    pub const fn toggles(self) -> bool {
        matches!(self, Self::Flashlight)
    }

    /// How many rounds its magazine holds, splats a can, how much breath a throat, or how many a stack: 0
    /// for what never runs out.
    pub const fn capacity(self) -> u16 {
        match (self, self.magazine()) {
            (Self::Spray(_), _) => paint::CAN,
            (Self::Throat, _) => BREATH,
            (Self::Camera, _) => FLASH,
            (Self::Part, _) => u16::MAX,
            // A new one shines.
            (Self::Flashlight, _) => 1,
            (_, Some(magazine)) => magazine.capacity as u16,
            (_, None) => 0,
        }
    }

    /// How much of that a use takes, which it needs.
    pub const fn spends(self) -> u16 {
        match (self, self.capacity()) {
            (Self::Throat | Self::Camera, capacity) => capacity,
            (Self::Part | Self::Flashlight, _) | (_, 0) => 0,
            _ => 1,
        }
    }
}

/// What striking with `item`, or with bare hands, does: a club its own blow, anything else one that
/// hurts more the heavier it is.
pub fn blow(item: Option<ItemKind>) -> ItemUsage {
    let definition = item.map(ItemKind::definition);
    match definition {
        Some(definition) if definition.usage.style == UseStyle::Swing => definition.usage,
        _ => ItemUsage {
            style: UseStyle::Swing,
            range: 2.0,
            radius: 0.3,
            impulse: 90.0,
            damage: 14.0 + 3.0 * definition.map_or(0.0, |definition| definition.prop.mass),
            cooldown: 30,
            repeats: true,
            magazine: None,
        },
    }
}

/// The last time a player used an item, if it ever did. On an item lying in the world, the last time a blow set it
/// off (see [`LastUse::set_off`]): what it does then, it does from its middle, the way it lies.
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

/// A single use of an item, or a blow.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub struct ItemUse {
    /// `None` for a blow with bare hands.
    pub item: Option<ItemKind>,
    pub tick: Tick,
    /// Where the player was aiming.
    pub aim: Aim,
    pub kind: UseKind,
}

/// What a player did with its item.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum UseKind {
    /// Swung it, or fired it.
    #[default]
    Use,
    /// Started reloading it.
    Reload,
    /// Struck with it, or with bare hands (see [`blow`]).
    Strike,
}

impl ItemUse {
    /// What it does to what it reaches.
    pub fn usage(&self) -> ItemUsage {
        match (self.kind, self.item) {
            (UseKind::Use | UseKind::Reload, Some(item)) => item.definition().usage,
            (UseKind::Strike, item) | (_, item @ None) => blow(item),
        }
    }

    /// How many ticks it lasts: until the item can be used again.
    pub fn duration(&self) -> u32 {
        let usage = self.usage();
        match (self.kind, usage.magazine) {
            (UseKind::Reload, Some(magazine)) => magazine.reload,
            _ => usage.cooldown,
        }
    }

    /// Whether `tick` is the last one of a reload: its rounds go in then.
    fn ends_reload_on(&self, tick: Tick) -> bool {
        self.kind == UseKind::Reload && i64::from(tick - self.tick) == i64::from(self.duration())
    }
}

impl LastUse {
    /// A use happens at once: it's shown when the interpolation timeline reaches it, in step with
    /// the interpolated position of the player.
    pub(crate) fn interpolate(start: Self, end: Self, t: f32) -> Self {
        if t < 1.0 { start } else { end }
    }

    /// The use that a blow on `item`, which lies in the world, sets off on `tick`, if it does anything without a hand
    /// to swing it, has what that takes, and isn't at it already.
    pub fn set_off(&self, item: Carried, aim: Aim, tick: Tick) -> Option<ItemUse> {
        let Carried { item, loaded } = item;
        let works = item.definition().usage.style != UseStyle::Swing && loaded >= item.spends();
        (works.then(|| self.next(Some(item), aim, tick, UseKind::Use))).flatten()
    }

    /// Whether `item` can be used on `tick`: the last use is over. A reload doesn't hold up another
    /// item, nor a blow: putting the gun away or striking with it abandons it.
    fn ready(&self, item: Option<ItemKind>, tick: Tick, kind: UseKind) -> bool {
        self.0.is_none_or(|last| {
            let abandoned =
                last.kind == UseKind::Reload && (last.item != item || kind == UseKind::Strike);
            abandoned || i64::from(tick - last.tick) >= i64::from(last.duration())
        })
    }

    /// The use that starts on `tick`, unless the last one is still going on.
    fn next(&self, item: Option<ItemKind>, aim: Aim, tick: Tick, kind: UseKind) -> Option<ItemUse> {
        self.ready(item, tick, kind).then_some(ItemUse {
            item,
            tick,
            aim,
            kind,
        })
    }
}

/// Whether a player's trigger was let go since its last shot: a gun that doesn't repeat fires
/// once per press.
///
/// It's predicted with the rest, so that a rollback replays the presses the same way. Only the
/// owner needs it; it changes on the presses and releases of the button only.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect, Deref, DerefMut,
)]
pub struct Trigger {
    pub released: bool,
}

impl Default for Trigger {
    fn default() -> Self {
        Self { released: true }
    }
}

/// What a player holding `item`, with `loaded` rounds in it, does on a tick where it holds
/// `actions` and its trigger is as `trigger` says. `None`: nothing.
fn wanted_use(
    item: ItemKind,
    loaded: u16,
    inventory: &Inventory,
    actions: Actions,
    trigger: Trigger,
) -> Option<UseKind> {
    let usage = item.definition().usage;
    let pulled = actions.contains(Actions::USE) && (usage.repeats || trigger.released);
    let Some(magazine) = usage.magazine else {
        // An empty can does nothing, nor does a throat out of breath, nor a flash that charges.
        return (pulled && loaded >= item.spends()).then_some(UseKind::Use);
    };
    if pulled && loaded > 0 {
        return Some(UseKind::Use);
    }
    // Pulling the trigger of an empty gun reloads it, as asking to does.
    let can_reload =
        loaded < u16::from(magazine.capacity) && inventory.ammunition().rounds(magazine.ammo) > 0;
    (can_reload && (pulled || actions.contains(Actions::RELOAD))).then_some(UseKind::Reload)
}

fn use_items(
    timeline: Res<LocalTimeline>,
    mut players: Query<(
        &ActionState<PlayerInput>,
        &mut Inventory,
        &SelectedSlot,
        &mut LastUse,
        &mut Trigger,
        Option<&Life>,
    )>,
) {
    let now = timeline.tick();
    for (input, mut inventory, selected, mut last_use, mut trigger, life) in &mut players {
        let actions = input.0.actions();
        let pulled = actions.contains(Actions::USE);
        let released = trigger.released || !pulled;
        let alive = life.is_none_or(Life::is_alive);
        let carried = inventory.carried(selected.0);
        let item = carried.map(|carried| carried.item);
        let wanted = if !alive {
            None
        } else if actions.contains(Actions::STRIKE) {
            Some(UseKind::Strike)
        } else {
            // Empty hands grab props instead.
            carried.and_then(|carried| {
                let trigger = Trigger { released };
                wanted_use(carried.item, carried.loaded, &inventory, actions, trigger)
            })
        };
        let used = wanted.and_then(|kind| last_use.next(item, input.0.aim(), now, kind));
        // Only accessed mutably when they change: they'd be re-sent otherwise.
        let fired = used.is_some_and(|item_use| item_use.kind == UseKind::Use);
        trigger.set_if_neq(Trigger {
            released: released && !(fired && pulled),
        });
        if let Some(item_use) = used {
            if fired && item.is_some_and(|item| item.capacity() > 0) {
                inventory.fire(selected.0);
            }
            last_use.0 = Some(item_use);
        }
    }
}

/// The rounds of a reload go in when it ends, if the gun is still in hand.
fn finish_reloads(
    timeline: Res<LocalTimeline>,
    mut players: Query<(&LastUse, &SelectedSlot, &mut Inventory, Option<&Life>)>,
) {
    let now = timeline.tick();
    for (last_use, selected, mut inventory, life) in &mut players {
        let Some(reload) = last_use.0.filter(|last| last.ends_reload_on(now)) else {
            continue;
        };
        let in_hand = inventory.get(selected.0) == reload.item;
        if in_hand && life.is_none_or(Life::is_alive) {
            inventory.reload(selected.0);
        }
    }
}

/// Throats catch their breath and flashes charge, a point at a time, on every player's same tick.
fn catch_breath(timeline: Res<LocalTimeline>, mut players: Query<&mut Inventory>) {
    if !timeline.tick().0.is_multiple_of(BREATH_TICKS) {
        return;
    }
    for mut inventory in &mut players {
        // Only accessed mutably when it changes: it'd be re-sent otherwise.
        if inventory.is_out_of_breath() {
            inventory.catch_breath();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::HotbarSlot;

    const PISTOL_CAPACITY: u16 = 12;

    #[test]
    fn uses_wait_for_the_cooldown() {
        let aim = Aim::default();
        let cooldown = ItemKind::Hammer.definition().usage.cooldown;
        let mut last_use = LastUse::default();
        let start = Tick(1_000);
        let first = last_use.next(Some(ItemKind::Hammer), aim, start, UseKind::Use);
        assert!(first.is_some());
        last_use.0 = first;
        let almost = start + (cooldown as i32 - 1);
        assert_eq!(
            last_use.next(Some(ItemKind::Hammer), aim, almost, UseKind::Use),
            None
        );
        // Switching to a faster item doesn't skip the cooldown.
        assert_eq!(
            last_use.next(Some(ItemKind::Pistol), aim, almost, UseKind::Use),
            None
        );
        let ready = start + cooldown as i32;
        assert!(
            last_use
                .next(Some(ItemKind::Pistol), aim, ready, UseKind::Use)
                .is_some()
        );
    }

    #[test]
    fn a_reload_holds_up_its_gun_only() {
        let aim = Aim::default();
        let start = Tick(50);
        let reload = ItemKind::Rifle.magazine().unwrap().reload;
        let last_use = LastUse(Some(ItemUse {
            item: Some(ItemKind::Rifle),
            tick: start,
            aim,
            kind: UseKind::Reload,
        }));
        let during = start + (reload as i32 - 1);
        assert!(!last_use.ready(Some(ItemKind::Rifle), during, UseKind::Use));
        assert!(last_use.ready(Some(ItemKind::Bat), during, UseKind::Use));
        // Striking with the gun abandons its reload.
        assert!(last_use.ready(Some(ItemKind::Rifle), during, UseKind::Strike));
        assert!(last_use.ready(Some(ItemKind::Rifle), start + reload as i32, UseKind::Use));
        assert!(last_use.0.unwrap().ends_reload_on(start + reload as i32));
        assert!(!last_use.0.unwrap().ends_reload_on(during));
    }

    #[test]
    fn definitions_are_usable() {
        for item in ItemKind::ALL {
            let ItemDefinition { prop, usage } = item.definition();
            assert!(prop.mass > 0.0, "{}", prop.label);
            let screams = usage.style == UseStyle::Scream;
            assert_eq!(usage.range > 0.0, !screams, "{}", prop.label);
            assert!(usage.radius >= 0.0, "{}", prop.label);
            assert!(usage.cooldown > 0, "{}", prop.label);
            // Everything hits but paint, light and a voice.
            let hits = !screams
                && !matches!(
                    usage.style,
                    UseStyle::Spray | UseStyle::Flash | UseStyle::Switch
                );
            assert_eq!(usage.impulse > 0.0, hits, "{}", prop.label);
            assert_eq!(usage.damage > 0.0, hits, "{}", prop.label);
            // Guns, and only guns, take rounds.
            let is_gun = usage.style == UseStyle::Shot;
            assert_eq!(usage.magazine.is_some(), is_gun, "{}", prop.label);
            if let Some(magazine) = usage.magazine {
                assert!(magazine.capacity > 0 && magazine.reload > usage.cooldown);
                assert!(u16::from(magazine.capacity) <= magazine.ammo.max_carried());
            }
        }
    }

    #[test]
    fn uses_show_at_the_end_of_interpolation() {
        let start = LastUse::default();
        let end = LastUse(start.next(Some(ItemKind::Bat), Aim::default(), Tick(1), UseKind::Use));
        assert_eq!(LastUse::interpolate(start, end, 0.99), start);
        assert_eq!(LastUse::interpolate(start, end, 1.0), end);
    }

    #[test]
    fn everything_strikes_and_clubs_strike_as_they_are_used() {
        let hands = blow(None);
        for item in ItemKind::ALL {
            let (usage, blow) = (item.definition().usage, blow(Some(item)));
            assert_eq!(blow.style, UseStyle::Swing);
            assert!(blow.damage > hands.damage && blow.magazine.is_none());
            assert_eq!(blow == usage, usage.style == UseStyle::Swing, "{item:?}");
        }
    }

    fn armed() -> Trigger {
        Trigger { released: true }
    }

    #[test]
    fn a_pistol_fires_once_per_press_and_a_rifle_while_held() {
        let inventory = Inventory::default();
        let fire = Actions::USE;
        let held = Trigger { released: false };
        let pistol = |trigger| wanted_use(ItemKind::Pistol, 5, &inventory, fire, trigger);
        assert_eq!(pistol(armed()), Some(UseKind::Use));
        assert_eq!(pistol(held), None);
        let rifle = wanted_use(ItemKind::Rifle, 5, &inventory, fire, held);
        assert_eq!(rifle, Some(UseKind::Use));
        // Clubs never run out; a can does, and is never reloaded.
        let bat = wanted_use(ItemKind::Bat, 0, &inventory, fire, held);
        assert_eq!(bat, Some(UseKind::Use));
        let can = |loaded, actions| {
            wanted_use(
                ItemKind::Spray(Paint::Red),
                loaded,
                &inventory,
                actions,
                held,
            )
        };
        assert_eq!(can(1, fire), Some(UseKind::Use));
        assert_eq!(can(0, fire), None);
        assert_eq!(can(0, Actions::RELOAD), None);
    }

    #[test]
    fn empty_guns_reload_from_what_is_carried() {
        let mut inventory = Inventory::default();
        let wanted = |inventory: &Inventory, loaded, actions| {
            wanted_use(ItemKind::Pistol, loaded, inventory, actions, armed())
        };
        // Nothing to reload with: an empty gun only clicks.
        assert_eq!(wanted(&inventory, 0, Actions::USE), None);
        assert_eq!(wanted(&inventory, 3, Actions::RELOAD), None);
        inventory.restock(AmmoKind::Pistol, 20);
        assert_eq!(wanted(&inventory, 0, Actions::USE), Some(UseKind::Reload));
        assert_eq!(
            wanted(&inventory, 3, Actions::RELOAD),
            Some(UseKind::Reload)
        );
        // A full magazine isn't reloaded.
        let full = wanted(&inventory, PISTOL_CAPACITY, Actions::RELOAD);
        assert_eq!(full, None);
    }

    /// Runs the item systems on `ticks` ticks, holding `actions`.
    fn run(app: &mut App, player: Entity, actions: Actions, ticks: u32) {
        for _ in 0..ticks {
            let mut entity = app.world_mut().entity_mut(player);
            entity.get_mut::<ActionState<PlayerInput>>().unwrap().0 =
                PlayerInput::new(Vec2::ZERO, actions);
            app.world_mut().run_schedule(FixedUpdate);
            let mut timeline = app.world_mut().resource_mut::<LocalTimeline>();
            timeline.apply_delta(1);
        }
    }

    #[test]
    fn firing_spends_rounds_and_reloading_brings_them_back() {
        let mut app = App::new();
        app.init_resource::<LocalTimeline>();
        app.add_plugins(ItemPlugin);
        let slot = HotbarSlot::default();
        let mut inventory = Inventory::default();
        inventory.insert(ItemKind::Pistol, slot);
        inventory.restock(AmmoKind::Pistol, 30);
        let player = app
            .world_mut()
            .spawn((
                ActionState::<PlayerInput>::default(),
                inventory,
                SelectedSlot(slot),
                LastUse::default(),
                Trigger::default(),
            ))
            .id();
        let loaded = |app: &App| {
            let inventory = app.world().get::<Inventory>(player).unwrap();
            let carried = inventory.carried(slot).unwrap();
            (
                carried.loaded,
                inventory.ammunition().rounds(AmmoKind::Pistol),
            )
        };
        // Held down, a pistol fires once.
        run(&mut app, player, Actions::USE, 30);
        assert_eq!(loaded(&app), (PISTOL_CAPACITY - 1, 30));
        // Each press fires once more.
        for _ in 0..3 {
            run(&mut app, player, Actions::NONE, 12);
            run(&mut app, player, Actions::USE, 1);
        }
        assert_eq!(loaded(&app), (PISTOL_CAPACITY - 4, 30));
        // Once the last shot is over, a reload takes its time, then fills the magazine from what is
        // carried.
        run(&mut app, player, Actions::NONE, 12);
        run(&mut app, player, Actions::RELOAD, 1);
        let reload = ItemKind::Pistol.magazine().unwrap().reload;
        run(&mut app, player, Actions::NONE, reload - 1);
        assert_eq!(loaded(&app), (PISTOL_CAPACITY - 4, 30));
        run(&mut app, player, Actions::NONE, 1);
        assert_eq!(loaded(&app), (PISTOL_CAPACITY, 26));
        // Striking with it, trigger pulled or not, fires nothing.
        run(&mut app, player, Actions::STRIKE | Actions::USE, 20);
        assert_eq!(loaded(&app), (PISTOL_CAPACITY, 26));
        let last = app.world().get::<LastUse>(player).unwrap().0.unwrap();
        assert_eq!(last.kind, UseKind::Strike);
    }

    #[test]
    fn a_flashlight_shines_as_it_is_found_and_each_press_turns_it_off_or_on() {
        let slot = HotbarSlot::default();
        let mut inventory = Inventory::default();
        assert!(inventory.insert(ItemKind::Flashlight, slot));
        for on in [true, false, true, false] {
            assert_eq!(inventory.is_lit(), on);
            let carried = inventory.carried(slot).unwrap();
            let (used, trigger) = (Actions::USE, Trigger::default());
            let used = wanted_use(carried.item, carried.loaded, &inventory, used, trigger);
            assert_eq!(used, Some(UseKind::Use), "off or on");
            inventory.fire(slot);
        }
        assert!(!inventory.is_out_of_breath(), "it isn't a flash");
    }

    #[test]
    fn a_blow_sets_off_what_works_by_itself_while_it_can() {
        let (aim, now) = (Aim::default(), Tick(100));
        let set_off = |last: LastUse, item: Carried| last.set_off(item, aim, now).is_some();
        for item in ItemKind::ALL {
            let works = item.definition().usage.style != UseStyle::Swing;
            assert_eq!(set_off(LastUse::default(), item.into()), works, "{item:?}");
        }
        let empty = Carried::new(ItemKind::Pistol, 0);
        assert!(!set_off(LastUse::default(), empty));
        // Off, it is turned on.
        let off = Carried::new(ItemKind::Flashlight, 0);
        assert!(set_off(LastUse::default(), off) && off.used().loaded == 1);
        // Not twice at once.
        let just = LastUse(LastUse::default().set_off(ItemKind::Pistol.into(), aim, now - 1));
        assert!(!set_off(just, ItemKind::Pistol.into()));
    }

    #[test]
    fn a_throat_screams_only_with_all_its_breath() {
        let slot = HotbarSlot::default();
        let mut inventory = Inventory::default();
        assert!(inventory.insert(ItemKind::Throat, slot));
        let screams = |inventory: &Inventory| {
            let carried = inventory.carried(slot).unwrap();
            let (used, trigger) = (Actions::USE, Trigger::default());
            wanted_use(carried.item, carried.loaded, inventory, used, trigger).is_some()
        };
        assert!(screams(&inventory) && !inventory.is_out_of_breath());
        inventory.fire(slot);
        for _ in 0..BREATH {
            assert!(!screams(&inventory) && inventory.is_out_of_breath());
            inventory.catch_breath();
        }
        assert!(screams(&inventory) && !inventory.is_out_of_breath());
    }
}
