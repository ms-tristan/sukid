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
use sukid_shared::battery::{self, Charge, Charger, Giving, Power};
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::items::{AmmoKind, ItemKind, Loaded};
use sukid_shared::life::Life;
use sukid_shared::names::PlayerName;
use sukid_shared::pickups::Supply;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Health, Orientation, PlayerId, Traversal};
use sukid_shared::ragdoll::Corpse;
use sukid_shared::samovar::is_upright;
use sukid_shared::train::stall::Good;
use sukid_shared::upgrades::Upgrades;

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
    player: Query<(&Inventory, &SelectedSlot, &Health, &Upgrades), LocalPlayer>,
    me: Query<(&PlayerId, &Life, &Giving, &Traversal), LocalPlayer>,
    players: Query<(&PlayerId, &PlayerName, &Life, Option<&Power>)>,
    bodies: Query<&Corpse>,
    props: Query<
        (
            &Orientation,
            Option<&Charge>,
            Option<&Charger>,
            Option<&Loaded>,
        ),
        With<PropKind>,
    >,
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
        | Target::Pump
        | Target::Coupler
        | Target::Bolted(..)
        | Target::Strip(..)
        | Target::Good(_)
        | Target::HornButton(_)
        | Target::Usable(..)
        | Target::Teammate(_)
        | Target::Grabbing => palette::ACCENT,
    };
    let is_usable = match *target {
        Target::Usable(hit, Use::PutOn) => !hands.wear(hit.kind),
        Target::Usable(_, usage) => !matches!(usage, Use::Unpowered | Use::Listen),
        Target::Good(good) => hands.parts >= good.price,
        Target::Switch(_) | Target::Lever | Target::Brake(_) | Target::HornButton(true) => true,
        Target::Pump => hands.are_empty,
        Target::Coupler => true,
        _ => false,
    };
    let size = px(if is_usable { RING } else { SIZE });
    let (border, node) = &mut *crosshair;
    border.set_if_neq(BorderColor::all(color));
    // Writing the node every frame would lay the interface out again every frame.
    if node.width != size {
        (node.width, node.height) = (size, size);
    }
    let me = me.single().ok();
    let is_out =
        me.is_some_and(|(_, life, _, traversal)| !life.is_alive() || traversal.waking().is_some());
    let gives_to = me.and_then(|(_, _, giving, _)| giving.0);
    // The wheel opens over the crosshair: no prompt across it. Nor for who can't do anything.
    let text = if wheel.is_open() || is_out {
        String::new()
    } else if let Some(text) = players.iter().find_map(|(id, name, life, power)| {
        // Reviving and giving go on wherever the player looks meanwhile.
        if gives_to == Some(id.0) {
            return Some(format!("Giving {name} your battery: {}", percent_of(power)));
        }
        let revival = life.down()?.revival?;
        let mine = me.is_some_and(|(me, ..)| me.0 == revival.by);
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
        let teammate = players.iter().find(|(id, _, life, _)| match *target {
            Target::Teammate(teammate) => id.0 == teammate,
            _ => (aimed.zip(life.down())).is_some_and(|(body, down)| down.corpse == body.id),
        });
        match teammate {
            Some((_, name, life, power)) => {
                help(name, life, power.copied(), hands, &settings, device.0)
            }
            None => {
                let mut text = describe(*target, hands, &settings, device.0);
                if let Target::Prop(hit) | Target::Usable(hit, _) = *target
                    && let Ok((turn, charge, charger, loaded)) = props.get(hit.entity)
                    && let Some(purpose) = match charger {
                        Some(charger) => Some(holds(charger)),
                        None => purpose(hit.kind, turn.0, charge, loaded),
                    }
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

/// Said of a kit whoever looks at it has already.
const WORN: &str = "You wear one already";

/// What the player can do with its hands, and what it can take.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hands {
    are_empty: bool,
    inventory_is_full: bool,
    /// How many it has: one more goes with them, whatever else it carries.
    parts: u16,
    /// Whether it can carry more rounds of some kind.
    has_room_for_rounds: bool,
    is_wounded: bool,
    upgrades: Upgrades,
}

impl Hands {
    fn of(
        (inventory, selected, health, upgrades): (&Inventory, &SelectedSlot, &Health, &Upgrades),
    ) -> Self {
        Self {
            are_empty: inventory.get(selected.0).is_none(),
            inventory_is_full: inventory.free_slot(selected.0).is_none(),
            parts: inventory.count(ItemKind::Part),
            has_room_for_rounds: AmmoKind::ALL
                .into_iter()
                .any(|kind| inventory.ammunition().room(kind) > 0),
            is_wounded: !health.is_full(),
            upgrades: *upgrades,
        }
    }

    /// Whether a kit of this kind is on them already.
    fn wear(&self, kind: PropKind) -> bool {
        matches!(kind, PropKind::Upgrade(kit) if self.upgrades.has(kit))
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

/// What is left in a robot's battery.
fn percent_of(power: Option<&Power>) -> String {
    format!(
        "{:.0}%",
        (100.0 * power.map_or(1.0, |power| power.0)).ceil()
    )
}

/// What the player can do for `name`, on its feet or down.
fn help(
    name: &PlayerName,
    life: &Life,
    power: Option<Power>,
    hands: Hands,
    settings: &Settings,
    device: Option<PadStyle>,
) -> String {
    let label = |action| settings.bindings.label(action, device);
    let hold = label(Action::PickUp);
    let left = percent_of(power.as_ref());
    let is_flat = |down| power.is_some_and(|power| battery::is_too_flat(down, power));
    let mut text = match life.down() {
        Some(down) if is_flat(down) => {
            format!("{name}, out of battery\n[{hold}] Hold to give some of yours")
        }
        Some(_) => format!("{name}\n[{hold}] Hold to revive"),
        None if power.is_some_and(|power| battery::takes(life, power)) => {
            return format!("{name}, battery {left}\n[{hold}] Hold to give some of yours");
        }
        None => return format!("{name}, battery full"),
    };
    if hands.are_empty {
        text += &format!("\n[{}] Hold to drag", label(Action::Use));
    }
    text
}

/// What is left in the batteries of a charger, and what it is good for.
fn holds(charger: &Charger) -> String {
    let left: Vec<_> = (charger.batteries.iter().flatten())
        .map(|left| format!("{:.0}%", (100.0 * left).ceil()))
        .collect();
    match &left[..] {
        [] => "No battery: set one against its back".to_owned(),
        left if charger.left() > 0.0 => {
            format!("{} left: stand against it to charge", left.join(" and "))
        }
        _ => "Flat: it needs another battery".to_owned(),
    }
}

/// What a prop is good for, turned by `turn`, with `charge` left in it or `loaded`, if nothing else tells.
fn purpose(
    kind: PropKind,
    turn: Quat,
    charge: Option<&Charge>,
    loaded: Option<&Loaded>,
) -> Option<String> {
    match kind {
        PropKind::Item(ItemKind::Part) => {
            let count = loaded.map_or(1, |loaded| loaded.0);
            (count > 1).then(|| format!("A pile of {count}"))
        }
        PropKind::Samovar if is_upright(turn) => {
            Some("Warm: heals who stays by it, in a train too".to_owned())
        }
        PropKind::Samovar => Some("Spilt: stand it up for it to warm again".to_owned()),
        PropKind::Battery => Some(match charge.map_or(1.0, |charge| charge.0) {
            left if left > 0.0 => {
                format!(
                    "{:.0}% left: it goes on the back of a charger",
                    (100.0 * left).ceil()
                )
            }
            _ => "Flat: there are others in the stations' technical rooms".to_owned(),
        }),
        PropKind::Rockfall => Some(
            "A barrel going off beside it would clear it: the stations' technical rooms have one"
                .to_owned(),
        ),
        _ => None,
    }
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
        Target::Bolted(kind, loosened) => {
            let hold = settings.bindings.label(Action::PickUp, device);
            let label = kind.definition().label;
            return match loosened {
                0 => format!("{label}, bolted on\n[{hold}] Hold to unbolt"),
                _ => format!("{label}, {loosened}% unbolted\n[{hold}] Hold to unbolt"),
            };
        }
        Target::Strip(kind, out) => {
            let label = kind.definition().label;
            let done = match out {
                0 => String::new(),
                _ => format!(", {out}% stripped"),
            };
            let hold = settings.bindings.label(Action::PickUp, device);
            let mut text = format!("{label}{done}\n[{hold}] Hold to take a part out of it");
            if hands.are_empty {
                let drag = settings.bindings.label(Action::Use, device);
                text += &format!("\n[{drag}] Hold to drag");
            }
            return text;
        }
        Target::Good(Good { kind, price }) => {
            let label = kind.definition().label;
            let cost = match price {
                1 => "1 robot part".to_owned(),
                _ => format!("{price} robot parts"),
            };
            let buy = match hands.parts >= price {
                true => format!("[{}] Buy", settings.bindings.label(Action::PickUp, device)),
                false => format!("You have {}", hands.parts),
            };
            let effect = match kind {
                _ if hands.wear(kind) => format!("{WORN}\n"),
                PropKind::Upgrade(kit) => format!("{}\n", kit.effect()),
                _ => String::new(),
            };
            return format!("{label}, {cost}\n{effect}{buy}");
        }
        Target::Coupler => {
            let press = settings.bindings.label(Action::PickUp, device);
            return format!("Coupling\n[{press}] Uncouple");
        }
        Target::Pump if hands.are_empty => {
            let hold = settings.bindings.label(Action::Use, device);
            return format!("Pump\n[{hold}] Hold to pump");
        }
        Target::Pump => return "Pump\nIt takes both hands, empty".to_owned(),
        Target::HornButton(true) => {
            let press = settings.bindings.label(Action::PickUp, device);
            return format!("Train horn\n[{press}] Sound it");
        }
        Target::HornButton(false) => {
            return "Horn button\nNo horn on the bracket outside, on the front".to_owned();
        }
        // Others left some at the ends of the side branches.
        Target::EmptyMount {
            kind: PropKind::Headlamp,
            ..
        } => {
            return "Headlamp bracket, empty\nOthers must have left one down a side branch"
                .to_owned();
        }
        Target::EmptyMount {
            kind: PropKind::Pump,
            ..
        } => {
            return "Bare deck\nA pump or an engine would drive it".to_owned();
        }
        Target::EmptyMount {
            kind: PropKind::Charger,
            ..
        } => {
            return "Room for a charger\nThe train runs on the batteries of the one set here"
                .to_owned();
        }
        Target::EmptyMount { kind, in_town } => {
            let place = match in_town && kind == PropKind::Engine {
                true => "up in the town",
                false => "in a station's technical room",
            };
            return match kind {
                PropKind::Horn => {
                    format!("Horn bracket, empty\nThere must be a horn left {place}")
                }
                _ => format!(
                    "Engine mount, empty\nA pump does until there is an engine: one must be left {place}"
                ),
            };
        }
        // Told by `help`.
        Target::Teammate(_) | Target::Nothing | Target::Grabbing => return String::new(),
    };
    let definition = hit.kind.definition();
    if hit.kind.is_fixed() {
        let mut text = definition.label.to_owned();
        let what = match usage {
            Some(Use::Call) => "Call the merchant",
            Some(Use::Throw) => "Throw it",
            _ => return text,
        };
        let press = settings.bindings.label(Action::PickUp, device);
        text += &format!("\n[{press}] {what}");
        return text;
    }
    let mut lines = vec![format!("{} ({} kg)", definition.label, definition.mass)];
    if let PropKind::Upgrade(kit) = hit.kind {
        lines.push(kit.effect().to_owned());
    }
    if let Some(usage) = usage {
        let press = settings.bindings.label(Action::PickUp, device);
        lines.push(match usage {
            Use::MoveLever => format!("[{press}] Move its lever, by the end aimed at"),
            Use::Sound => format!("[{press}] Sound it"),
            Use::Unpowered => {
                "No power: the train needs a charger, with a battery on it".to_owned()
            }
            Use::TakeOut => format!("[{press}] Take out a battery"),
            Use::SwitchOn => format!("[{press}] Switch on"),
            Use::SwitchOff => format!("[{press}] Switch off"),
            Use::PutOn if hands.wear(hit.kind) => WORN.to_owned(),
            Use::PutOn => format!("[{press}] Put it on"),
            // Told above.
            Use::Call | Use::Listen | Use::Throw => String::new(),
        });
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
    if let Some(item) = hit.kind.item() {
        lines.push(
            if hands.inventory_is_full && !(item.stacks() && hands.parts > 0) {
                "Inventory full".to_owned()
            } else {
                pick_up()
            },
        );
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
    use sukid_shared::life::DeathCause;
    use sukid_shared::props::PropHit;
    use sukid_shared::upgrades::Upgrade;

    fn prompt(kind: PropKind, are_empty: bool, inventory_is_full: bool) -> String {
        let hit = PropHit {
            entity: Entity::PLACEHOLDER,
            kind,
            distance: 1.0,
            is_met: true,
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
        let down = |cause| {
            Life::Downed(sukid_shared::life::Down {
                cause,
                until: lightyear::prelude::Tick(0),
                corpse: 0,
                revival: None,
            })
        };
        let prompt = |life, power, hands| {
            help(
                &name,
                &life,
                Some(Power(power)),
                hands,
                &Settings::default(),
                None,
            )
        };
        let fell = down(DeathCause::Fall);
        assert_eq!(
            prompt(fell, 0.1, hands(true)),
            "Ada\n[E] Hold to revive\n[Left click] Hold to drag"
        );
        assert_eq!(prompt(fell, 0.1, hands(false)), "Ada\n[E] Hold to revive");
        // Out of battery, it needs some first.
        assert_eq!(
            prompt(down(DeathCause::Drained), 0.0, hands(false)),
            "Ada, out of battery\n[E] Hold to give some of yours"
        );
        assert_eq!(
            prompt(down(DeathCause::Drained), battery::REVIVED, hands(false)),
            "Ada\n[E] Hold to revive"
        );
        assert_eq!(
            prompt(Life::Alive, 0.42, hands(true)),
            "Ada, battery 42%\n[E] Hold to give some of yours"
        );
        assert_eq!(prompt(Life::Alive, 1.0, hands(true)), "Ada, battery full");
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
            is_met: true,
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
            is_met: true,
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
        assert_eq!(
            describe(
                Target::Usable(engine, Use::Unpowered),
                Hands::default(),
                &Settings::default(),
                None
            ),
            "Engine (100 kg)\nNo power: the train needs a charger, with a battery on it"
        );
        let left = |charge| {
            purpose(
                PropKind::Battery,
                Quat::IDENTITY,
                Some(&Charge(charge)),
                None,
            )
        };
        assert!(left(0.614).unwrap().starts_with("62% left"));
        // The last of it isn't none.
        assert!(left(0.001).unwrap().starts_with("1% left"));
        assert!(left(0.0).unwrap().starts_with("Flat"));
        let on = |batteries| {
            holds(&Charger {
                batteries,
                robot: None,
            })
        };
        assert_eq!(
            on([Some(0.4), Some(1.0)]),
            "40% and 100% left: stand against it to charge"
        );
        assert!(on([None, Some(0.0)]).starts_with("Flat"));
        assert!(on([None; 2]).starts_with("No battery"));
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
        let kit = PropHit {
            kind: PropKind::Upgrade(Upgrade::Armour),
            ..engine
        };
        let mut upgrades = Upgrades::default();
        let look = |upgrades| {
            let hands = Hands {
                upgrades,
                ..default()
            };
            describe(
                Target::Usable(kit, Use::PutOn),
                hands,
                &Settings::default(),
                None,
            )
        };
        assert_eq!(
            look(upgrades),
            "Armour (12 kg)\nA quarter less damage\n[E] Put it on"
        );
        upgrades.add(Upgrade::Armour);
        assert!(look(upgrades).ends_with(WORN));
        let nothing = describe(
            Target::Nothing,
            Hands::default(),
            &Settings::default(),
            None,
        );
        assert_eq!(nothing, "");
    }
}
