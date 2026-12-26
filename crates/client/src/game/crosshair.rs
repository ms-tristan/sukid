//! The crosshair, and what the player can do with what is under it.

use super::GameState;
use super::aiming::{Target, Use};
use super::item_wheel::ItemWheel;
use super::players::LocalPlayer;
use crate::gamepad::{ActiveGamepad, PadStyle};
use crate::settings::{Action, Settings};
use crate::ui::{self, palette};
use bevy::picking::Pickable;
use bevy::prelude::*;
use lightyear::prelude::LocalTimeline;
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::items::AmmoKind;
use sukid_shared::life::Life;
use sukid_shared::names::PlayerName;
use sukid_shared::pickups::Supply;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Health, Orientation, PlayerId};
use sukid_shared::ragdoll::Corpse;
use sukid_shared::samovar::is_upright;

const SIZE: f32 = 3.0;
const BORDER: f32 = 1.5;
/// Its size as a ring, over what can be used.
const RING: f32 = 11.0;
/// How far under the crosshair the prompt is, in lines: clear of what the player looks at.
const PROMPT_OFFSET: f32 = 44.0;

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
                        border: px(BORDER).all(),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BorderColor::all(palette::TEXT),
                    Outline::new(px(1), px(0), Color::BLACK),
                ),
                (
                    Prompt,
                    Text::default(),
                    ui::GlyphText::default(),
                    ui::KeyHints,
                    TextFont::from_font_size(14.0),
                    TextColor(palette::TEXT),
                    TextLayout {
                        justify: Justify::Center,
                        linebreak: LineBreak::NoWrap,
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        top: px(PROMPT_OFFSET),
                        padding: UiRect::axes(px(9), px(2)),
                        ..default()
                    },
                    // Readable on bright and dark backgrounds alike.
                    BackgroundColor(palette::PLATE),
                    Visibility::Hidden,
                ),
            ],
        )],
    ));
}

fn update(
    target: Res<Target>,
    settings: Res<Settings>,
    device: Res<ActiveGamepad>,
    wheel: Res<ItemWheel>,
    player: Query<(&Inventory, &SelectedSlot, &Health), LocalPlayer>,
    me: Query<(&PlayerId, &Life), LocalPlayer>,
    players: Query<(&PlayerName, &Life)>,
    bodies: Query<&Corpse>,
    props: Query<&Orientation, With<PropKind>>,
    timeline: Res<LocalTimeline>,
    mut crosshair: Single<(&mut BorderColor, &mut Node), With<Crosshair>>,
    mut prompt: Single<(&mut ui::GlyphText, &mut Visibility), With<Prompt>>,
) {
    let hands = player.single().map(Hands::of).unwrap_or_default();
    let color = match *target {
        Target::Nothing | Target::EmptyMount { .. } => palette::TEXT,
        Target::Prop(_)
        | Target::Creature(_)
        | Target::Switch(_)
        | Target::Lever
        | Target::Brake(_)
        | Target::HornButton(_)
        | Target::Usable(..)
        | Target::Grabbing => palette::ACCENT,
    };
    let is_usable = matches!(
        *target,
        Target::Usable(..)
            | Target::Switch(_)
            | Target::Lever
            | Target::Brake(_)
            | Target::HornButton(true)
    );
    let size = px(if is_usable { RING } else { SIZE });
    let (border, node) = &mut *crosshair;
    border.set_if_neq(BorderColor::all(color));
    // Writing the node every frame would lay the interface out again every frame.
    if node.width != size {
        (node.width, node.height) = (size, size);
    }
    let fell = me.single().is_ok_and(|(_, life)| !life.is_alive());
    // The wheel opens over the crosshair: no prompt across it. Nor for who can't do anything.
    let text = if wheel.is_open() || fell {
        String::new()
    } else if let Some(text) = players.iter().find_map(|(name, life)| {
        // Reviving goes on wherever the player looks meanwhile.
        let revival = life.down()?.revival?;
        let mine = me.single().is_ok_and(|(me, _)| me.0 == revival.by);
        mine.then(|| {
            let done = 100.0 * revival.progress(timeline.tick());
            format!("Reviving {name}: {done:.0}%")
        })
    }) {
        text
    } else {
        let aimed = match *target {
            Target::Prop(hit) => bodies.get(hit.entity).ok(),
            _ => None,
        };
        let downed = aimed.and_then(|body| {
            players
                .iter()
                .find(|(_, life)| life.down().is_some_and(|down| down.corpse == body.id))
        });
        match downed {
            Some((name, _)) => revive(name, hands, &settings, device.0),
            None => {
                let mut text = describe(*target, hands, &settings, device.0);
                if let Target::Prop(hit) = *target
                    && let Ok(turn) = props.get(hit.entity)
                    && let Some(purpose) = purpose(hit.kind, turn.0)
                {
                    text += &format!("\n{purpose}");
                }
                text
            }
        }
    };
    let (prompt, visibility) = &mut *prompt;
    visibility.set_if_neq(if text.is_empty() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
    if prompt.0 != text {
        prompt.0 = text;
    }
}

/// What the player can do with its hands, and what it can take.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hands {
    are_empty: bool,
    inventory_is_full: bool,
    /// Whether it can carry more rounds of some kind.
    has_room_for_rounds: bool,
    is_wounded: bool,
}

impl Hands {
    fn of((inventory, selected, health): (&Inventory, &SelectedSlot, &Health)) -> Self {
        Self {
            are_empty: inventory.get(selected.0).is_none(),
            inventory_is_full: inventory.free_slot(selected.0).is_none(),
            has_room_for_rounds: AmmoKind::ALL
                .into_iter()
                .any(|kind| inventory.ammunition().room(kind) > 0),
            is_wounded: !health.is_full(),
        }
    }

    /// Whether the player would take these supplies: the server only gives them to who needs
    /// them.
    fn needs(&self, supply: Supply) -> bool {
        match supply {
            Supply::Rounds(_) => self.has_room_for_rounds,
            Supply::Health(_) => self.is_wounded,
        }
    }
}

/// What the player can do with the body of `name`, who is down.
fn revive(
    name: &PlayerName,
    hands: Hands,
    settings: &Settings,
    device: Option<PadStyle>,
) -> String {
    let label = |action| settings.bindings.label(action, device);
    let mut text = format!("{name}\n[{}] Hold to revive", label(Action::PickUp));
    if hands.are_empty {
        text += &format!("\n[{}] Hold to drag", label(Action::Use));
    }
    text
}

/// What a prop is good for, turned by `turn`, if nothing else tells.
fn purpose(kind: PropKind, turn: Quat) -> Option<&'static str> {
    (kind == PropKind::Samovar).then_some(if is_upright(turn) {
        "Warm: heals who stays by it, in a train too"
    } else {
        "Spilt: stand it up for it to warm again"
    })
}

fn describe(target: Target, hands: Hands, settings: &Settings, device: Option<PadStyle>) -> String {
    let (hit, usage) = match target {
        Target::Prop(hit) => (hit, None),
        Target::Usable(hit, usage) => (hit, Some(usage)),
        Target::Creature(creature) => {
            let label = creature.npc.kind.definition().label;
            return if hands.are_empty {
                let pet = settings.bindings.label(Action::Use, device);
                format!("{label}\n[{pet}] Pet")
            } else {
                label.to_owned()
            };
        }
        Target::Switch(way) => {
            let way = match way {
                0 => "straight on",
                1.. => "right",
                _ => "left",
            };
            let pull = settings.bindings.label(Action::PickUp, device);
            return format!("Track set {way}\n[{pull}] Switch");
        }
        // No word of what it moves.
        Target::Lever => {
            return format!("[{}]", settings.bindings.label(Action::PickUp, device));
        }
        Target::Brake(is_on) => {
            let (stands, does) = match is_on {
                true => ("on", "Let it off"),
                false => ("off", "Brake"),
            };
            let press = settings.bindings.label(Action::PickUp, device);
            return format!("Train brake, {stands}\n[{press}] {does}");
        }
        Target::HornButton(true) => {
            let press = settings.bindings.label(Action::PickUp, device);
            return format!("Train horn\n[{press}] Sound it");
        }
        Target::HornButton(false) => {
            return "Horn button\nNo horn on the bracket outside, on the front".to_owned();
        }
        Target::EmptyMount { kind, in_town } => {
            let place = match in_town && kind == PropKind::Engine {
                true => "up in the town",
                false => "in a station's technical room",
            };
            let (mount, part) = match kind {
                PropKind::Horn => ("Horn bracket", "a horn"),
                _ => ("Engine mount", "an engine"),
            };
            return format!("{mount}, empty\nThere must be {part} left {place}");
        }
        Target::Nothing | Target::Grabbing => return String::new(),
    };
    let definition = hit.kind.definition();
    let mut lines = vec![format!("{} ({} kg)", definition.label, definition.mass)];
    if let Some(usage) = usage {
        let does = match usage {
            Use::MoveLever => "Move its lever, by the end aimed at",
            Use::SwitchOn => "Switch on",
            Use::SwitchOff => "Switch off",
        };
        let press = settings.bindings.label(Action::PickUp, device);
        lines.push(format!("[{press}] {does}"));
    }
    let pick_up = || {
        format!(
            "[{}] Pick up",
            settings.bindings.label(Action::PickUp, device)
        )
    };
    if let Some(pickup) = hit.kind.pickup() {
        lines.push(match pickup.supply() {
            supply if hands.needs(supply) => pick_up(),
            Supply::Rounds(_) => "Ammunition full".to_owned(),
            Supply::Health(_) => "Health full".to_owned(),
        });
    }
    if hit.kind.item().is_some() {
        lines.push(if hands.inventory_is_full {
            "Inventory full".to_owned()
        } else {
            pick_up()
        });
    }
    if hands.are_empty {
        lines.push(format!(
            "[{}] Hold to drag",
            settings.bindings.label(Action::Use, device)
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::decorations::DecorationKind;
    use sukid_shared::items::ItemKind;
    use sukid_shared::props::PropHit;

    fn prompt(kind: PropKind, are_empty: bool, inventory_is_full: bool) -> String {
        let hit = PropHit {
            entity: Entity::PLACEHOLDER,
            kind,
            distance: 1.0,
        };
        let hands = Hands {
            are_empty,
            inventory_is_full,
            ..default()
        };
        describe(Target::Prop(hit), hands, &Settings::default(), None)
    }

    #[test]
    fn a_downed_teammate_can_be_revived_and_dragged() {
        let name = PlayerName::new("Ada").unwrap();
        let hands = |are_empty| Hands {
            are_empty,
            ..default()
        };
        let prompt = |hands| revive(&name, hands, &Settings::default(), None);
        assert_eq!(
            prompt(hands(true)),
            "Ada\n[E] Hold to revive\n[Left click] Hold to drag"
        );
        assert_eq!(prompt(hands(false)), "Ada\n[E] Hold to revive");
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
        // Supplies are only for who needs them.
        let kit = PropKind::Pickup(sukid_shared::pickups::PickupKind::FirstAid);
        let hit = PropHit {
            entity: Entity::PLACEHOLDER,
            kind: kit,
            distance: 1.0,
        };
        let wounded = Hands {
            is_wounded: true,
            ..default()
        };
        let take = |hands| describe(Target::Prop(hit), hands, &Settings::default(), None);
        assert_eq!(take(wounded), "First aid kit (1.5 kg)\n[E] Pick up");
        assert_eq!(
            take(Hands::default()),
            "First aid kit (1.5 kg)\nHealth full"
        );
        let cat = Target::Creature(sukid_shared::npc::NpcHit {
            entity: Entity::PLACEHOLDER,
            npc: sukid_shared::npc::Npc {
                kind: sukid_shared::npc::NpcKind::Cat,
                variant: 0,
            },
            distance: 1.0,
        });
        let empty = Hands {
            are_empty: true,
            ..default()
        };
        assert_eq!(
            describe(cat, empty, &Settings::default(), None),
            "Cat\n[Left click] Pet"
        );
        assert_eq!(
            describe(cat, Hands::default(), &Settings::default(), None),
            "Cat"
        );
        assert_eq!(
            describe(Target::Switch(-1), empty, &Settings::default(), None),
            "Track set left\n[E] Switch"
        );
        let engine = PropHit {
            entity: Entity::PLACEHOLDER,
            kind: PropKind::Engine,
            distance: 1.0,
        };
        assert_eq!(
            describe(
                Target::Usable(engine, Use::MoveLever),
                empty,
                &Settings::default(),
                None
            ),
            "Engine (100 kg)\n[E] Move its lever, by the end aimed at\n[Left click] Hold to drag"
        );
        let lamp = PropHit {
            kind: PropKind::Decoration(DecorationKind::StandingLamp),
            ..engine
        };
        assert_eq!(
            describe(
                Target::Usable(lamp, Use::SwitchOff),
                Hands::default(),
                &Settings::default(),
                None
            ),
            "Standing lamp (6 kg)\n[E] Switch off"
        );
        let nothing = describe(
            Target::Nothing,
            Hands::default(),
            &Settings::default(),
            None,
        );
        assert_eq!(nothing, "");
    }
}
