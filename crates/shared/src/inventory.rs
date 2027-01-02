//! What players carry: a hotbar of a few slots, one of which is in their hands, and the rounds
//! for their guns.

use crate::items::{AmmoKind, ItemKind, Loaded};
use crate::protocol::PlayerInput;
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;
use serde::{Deserialize, Serialize};

/// Number of slots of the hotbar.
pub const SLOT_COUNT: usize = 5;

/// One of the slots of the hotbar.
///
/// Decoding rejects slots that don't exist: only a modified client sends them.
#[derive(
    Serialize,
    Deserialize,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Reflect,
)]
#[serde(try_from = "u8", into = "u8")]
pub struct HotbarSlot(u8);

impl HotbarSlot {
    /// Every slot, in the order they're displayed.
    pub fn all() -> impl ExactSizeIterator<Item = Self> {
        (0..SLOT_COUNT).map(|index| Self(index as u8))
    }

    /// The slot at `index`, from 0.
    pub fn new(index: usize) -> Option<Self> {
        (index < SLOT_COUNT).then_some(Self(index as u8))
    }

    pub fn index(self) -> usize {
        self.0.into()
    }

    /// The slot `steps` further on the hotbar (backwards if negative), wrapping around its ends.
    pub fn cycled(self, steps: i32) -> Self {
        let index = (i32::from(self.0) + steps).rem_euclid(SLOT_COUNT as i32);
        Self(index as u8)
    }
}

impl TryFrom<u8> for HotbarSlot {
    type Error = UnknownSlot;

    fn try_from(index: u8) -> Result<Self, Self::Error> {
        Self::new(index.into()).ok_or(UnknownSlot(index))
    }
}

impl From<HotbarSlot> for u8 {
    fn from(slot: HotbarSlot) -> Self {
        slot.0
    }
}

/// A received [`HotbarSlot`] doesn't exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unknown hotbar slot {0}")]
pub struct UnknownSlot(u8);

/// The items a player carries, and the rounds for its guns.
#[derive(Component, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, Reflect)]
pub struct Inventory {
    slots: [Option<Carried>; SLOT_COUNT],
    ammunition: Ammunition,
}

/// An item in a slot.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub struct Carried {
    pub item: ItemKind,
    /// The rounds in its magazine, the paint left in a can, a throat's breath, how many are in a stack:
    /// always 0 for what has none.
    pub loaded: u16,
}

impl Carried {
    /// An item with `loaded` rounds (or paint) in it, at most what it holds.
    pub fn new(item: ItemKind, loaded: u16) -> Self {
        Self {
            item,
            loaded: loaded.min(item.capacity()),
        }
    }

    /// An item lying in the world, with what is left in it.
    pub fn lying(item: ItemKind, loaded: Option<&Loaded>) -> Self {
        loaded.map_or(item.into(), |loaded| Self::new(item, loaded.0))
    }

    /// The same once it was used: it spent what that takes, a round, a splat, all of its breath. Or it is turned on or
    /// off.
    pub fn used(self) -> Self {
        let loaded = match self.item.toggles() {
            true => 1 - self.loaded.min(1),
            false => self.loaded.saturating_sub(self.item.spends()),
        };
        Self { loaded, ..self }
    }
}

/// A new item: a gun comes with a full magazine, a can full of paint, what stacks alone.
impl From<ItemKind> for Carried {
    fn from(item: ItemKind) -> Self {
        Self::new(item, if item.stacks() { 1 } else { u16::MAX })
    }
}

/// The rounds a player carries for its guns, besides those in their magazines: up to
/// [`AmmoKind::max_carried`] of each kind.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub struct Ammunition([u16; AmmoKind::ALL.len()]);

impl Ammunition {
    pub fn rounds(&self, kind: AmmoKind) -> u16 {
        self.0[kind as usize]
    }

    /// How many more of `kind` can be carried.
    pub fn room(&self, kind: AmmoKind) -> u16 {
        kind.max_carried().saturating_sub(self.rounds(kind))
    }
}

impl Inventory {
    /// The item in a slot, if any.
    pub fn get(&self, slot: HotbarSlot) -> Option<ItemKind> {
        self.carried(slot).map(|carried| carried.item)
    }

    /// The item in a slot and its rounds, if any.
    pub fn carried(&self, slot: HotbarSlot) -> Option<Carried> {
        self.slots.get(slot.index()).copied().flatten()
    }

    /// Where a new item would go: in the player's hands (the `selected` slot) if they're empty,
    /// otherwise in the first empty slot. `None` if the inventory is full.
    pub fn free_slot(&self, selected: HotbarSlot) -> Option<HotbarSlot> {
        core::iter::once(selected)
            .chain(HotbarSlot::all())
            .find(|slot| self.get(*slot).is_none())
    }

    /// Where one more `item` would go: on those it stacks with, or in a free slot (see
    /// [`Inventory::free_slot`]).
    pub fn slot_for(&self, item: ItemKind, selected: HotbarSlot) -> Option<HotbarSlot> {
        let stack = || HotbarSlot::all().find(|slot| self.get(*slot) == Some(item));
        (item.stacks().then(stack).flatten()).or_else(|| self.free_slot(selected))
    }

    /// Adds an item (see [`Inventory::slot_for`]). Returns whether there was room for it.
    pub fn insert(&mut self, item: impl Into<Carried>, selected: HotbarSlot) -> bool {
        let item = item.into();
        let Some(slot) = self.slot_for(item.item, selected) else {
            return false;
        };
        let slot = &mut self.slots[slot.index()];
        *slot = Some(match *slot {
            Some(stack) => Carried::new(item.item, stack.loaded.saturating_add(item.loaded)),
            None => item,
        });
        true
    }

    /// Removes and returns the item of a slot, with its rounds: of a stack, one of them, or `whole`, all.
    pub fn take(&mut self, slot: HotbarSlot, whole: bool) -> Option<Carried> {
        let slot = self.slots.get_mut(slot.index())?;
        match slot {
            Some(stack) if stack.item.stacks() && stack.loaded > 1 && !whole => {
                stack.loaded -= 1;
                Some(stack.item.into())
            }
            _ => slot.take(),
        }
    }

    /// How many of an item that stacks are carried.
    pub fn count(&self, item: ItemKind) -> u16 {
        (self.items().find(|carried| carried.item == item)).map_or(0, |stack| stack.loaded)
    }

    /// Takes `count` of an item that stacks away, if there are as many. Returns whether there were.
    pub fn pay(&mut self, item: ItemKind, count: u16) -> bool {
        let slot = (self.slots.iter_mut()).find(|slot| {
            slot.is_some_and(|carried| carried.item == item && carried.loaded >= count)
        });
        let Some(slot) = slot else {
            return false;
        };
        *slot = (slot.take())
            .map(|stack| Carried::new(item, stack.loaded - count))
            .filter(|stack| stack.loaded > 0);
        true
    }

    /// Every carried item.
    pub fn items(&self) -> impl Iterator<Item = Carried> {
        self.slots.iter().copied().flatten()
    }

    pub fn ammunition(&self) -> &Ammunition {
        &self.ammunition
    }

    /// Adds up to `rounds` of `kind`, as many as there is room for. Returns how many were added.
    pub fn restock(&mut self, kind: AmmoKind, rounds: u16) -> u16 {
        let added = rounds.min(self.ammunition.room(kind));
        self.ammunition.0[kind as usize] += added;
        added
    }

    /// Uses the item in a slot (see [`Carried::used`]).
    pub(crate) fn fire(&mut self, slot: HotbarSlot) {
        if let Some(Some(carried)) = self.slots.get_mut(slot.index()) {
            *carried = carried.used();
        }
    }

    /// Whether a flashlight in it is on.
    pub fn is_lit(&self) -> bool {
        (self.items()).any(|Carried { item, loaded }| item.toggles() && loaded > 0)
    }

    /// Whether a throat in it hasn't all its breath, or a flash its charge.
    pub(crate) fn is_out_of_breath(&self) -> bool {
        (self.items()).any(|Carried { item, loaded }| item.recovers() && loaded < item.capacity())
    }

    /// Gives a point of breath to the throats in it, and of charge to the flashes.
    pub(crate) fn catch_breath(&mut self) {
        for carried in self.slots.iter_mut().flatten() {
            if carried.item.recovers() {
                *carried = Carried::new(carried.item, carried.loaded + 1);
            }
        }
    }

    /// Fills the magazine of the gun in a slot from the rounds carried, as far as they go.
    pub(crate) fn reload(&mut self, slot: HotbarSlot) {
        let Some(Some(carried)) = self.slots.get_mut(slot.index()) else {
            return;
        };
        let Some(magazine) = carried.item.magazine() else {
            return;
        };
        let carried_rounds = &mut self.ammunition.0[magazine.ammo as usize];
        let wanted = u16::from(magazine.capacity).saturating_sub(carried.loaded);
        let moved = wanted.min(*carried_rounds);
        *carried_rounds -= moved;
        carried.loaded += moved;
    }
}

/// The slot whose item the player has in its hands. Its hands are empty if the slot is.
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
    Hash,
    Reflect,
    Deref,
)]
pub struct SelectedSlot(pub HotbarSlot);

/// Selects the slots players ask for.
///
/// Inputs carry the selected slot itself rather than "next" or "previous": it's idempotent, so a
/// lost input can't leave the client and the server on different slots.
pub(crate) fn select_slots(mut players: Query<(&ActionState<PlayerInput>, &mut SelectedSlot)>) {
    for (input, mut selected) in &mut players {
        selected.set_if_neq(SelectedSlot(input.0.slot()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(index: usize) -> HotbarSlot {
        HotbarSlot::new(index).unwrap()
    }

    #[test]
    fn slots_cycle_around_the_hotbar() {
        assert_eq!(slot(0).cycled(1), slot(1));
        assert_eq!(slot(4).cycled(1), slot(0));
        assert_eq!(slot(0).cycled(-1), slot(4));
        assert_eq!(slot(2).cycled(-12), slot(0));
    }

    #[test]
    fn unknown_slots_are_rejected() {
        assert_eq!(HotbarSlot::new(SLOT_COUNT), None);
        assert!(postcard::from_bytes::<HotbarSlot>(&[SLOT_COUNT as u8]).is_err());
        assert!(postcard::from_bytes::<HotbarSlot>(&[0xff]).is_err());
        assert_eq!(postcard::from_bytes(&[4]), Ok(slot(4)));
    }

    #[test]
    fn items_go_in_hand_first_then_in_the_first_free_slot() {
        let mut inventory = Inventory::default();
        assert!(inventory.insert(ItemKind::Bat, slot(2)));
        assert_eq!(inventory.get(slot(2)), Some(ItemKind::Bat));
        assert!(inventory.insert(ItemKind::Hammer, slot(2)));
        assert_eq!(inventory.get(slot(0)), Some(ItemKind::Hammer));
        assert_eq!(inventory.items().count(), 2);
    }

    #[test]
    fn full_inventories_refuse_items() {
        let mut inventory = Inventory::default();
        for _ in 0..SLOT_COUNT {
            assert!(inventory.insert(ItemKind::Pistol, slot(0)));
        }
        let full = inventory.clone();
        assert_eq!(inventory.free_slot(slot(0)), None);
        assert!(!inventory.insert(ItemKind::Bat, slot(0)));
        assert_eq!(inventory, full);
    }

    #[test]
    fn taking_an_item_empties_its_slot() {
        let mut inventory = Inventory::default();
        inventory.insert(ItemKind::Bat, slot(1));
        assert_eq!(
            inventory.take(slot(1), false).map(|carried| carried.item),
            Some(ItemKind::Bat)
        );
        assert_eq!(inventory.take(slot(1), false), None);
        assert_eq!(inventory, Inventory::default());
    }

    #[test]
    fn parts_are_one_stack_dropped_one_at_a_time_or_whole() {
        let mut inventory = Inventory::default();
        for item in [ItemKind::Bat; SLOT_COUNT - 1] {
            assert!(inventory.insert(item, slot(0)));
        }
        let part = ItemKind::Part;
        for _ in 0..3 {
            assert!(inventory.insert(part, slot(0)));
        }
        // A full inventory takes more of what it has a stack of, and nothing else.
        assert!(!inventory.insert(ItemKind::Bat, slot(0)));
        assert!(inventory.insert(Carried::new(part, 300), slot(0)));
        assert_eq!(inventory.count(part), 303);
        assert!(!inventory.pay(part, 304));
        assert!(inventory.pay(part, 300));
        assert_eq!(inventory.take(slot(4), false), Some(part.into()));
        assert_eq!(inventory.count(part), 2);
        assert_eq!(inventory.take(slot(4), true), Some(Carried::new(part, 2)));
        assert_eq!(inventory.get(slot(4)), None);
        // Its last one spent, the slot is free again.
        assert!(inventory.insert(part, slot(0)) && inventory.pay(part, 1));
        assert_eq!(inventory.get(slot(4)), None);
    }

    #[test]
    fn new_guns_are_loaded_and_rounds_are_bounded() {
        let pistol = Carried::from(ItemKind::Pistol);
        assert_eq!(pistol.loaded, 12);
        assert_eq!(Carried::from(ItemKind::Bat).loaded, 0);
        assert_eq!(Carried::new(ItemKind::Rifle, 200).loaded, 30);
        let mut inventory = Inventory::default();
        assert_eq!(inventory.restock(AmmoKind::Rifle, 100), 100);
        let max = AmmoKind::Rifle.max_carried();
        assert_eq!(inventory.restock(AmmoKind::Rifle, u16::MAX), max - 100);
        assert_eq!(inventory.ammunition().rounds(AmmoKind::Rifle), max);
        assert_eq!(inventory.ammunition().room(AmmoKind::Rifle), 0);
        assert_eq!(inventory.ammunition().rounds(AmmoKind::Pistol), 0);
    }

    #[test]
    fn reloading_fills_the_magazine_as_far_as_the_rounds_go() {
        let mut inventory = Inventory::default();
        inventory.insert(Carried::new(ItemKind::Pistol, 2), slot(0));
        inventory.restock(AmmoKind::Pistol, 4);
        inventory.reload(slot(0));
        assert_eq!(inventory.carried(slot(0)).unwrap().loaded, 6);
        assert_eq!(inventory.ammunition().rounds(AmmoKind::Pistol), 0);
        inventory.restock(AmmoKind::Pistol, 40);
        inventory.reload(slot(0));
        assert_eq!(inventory.carried(slot(0)).unwrap().loaded, 12);
        assert_eq!(inventory.ammunition().rounds(AmmoKind::Pistol), 34);
        for _ in 0..20 {
            inventory.fire(slot(0));
        }
        assert_eq!(inventory.carried(slot(0)).unwrap().loaded, 0);
    }
}
