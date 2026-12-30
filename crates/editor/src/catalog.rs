//! Everything the editor can place: the content drawer's entries.
//!
//! The editor creates no behavior: it only places what the game's code already defines (the
//! [`Element`]s of the city, the [`PropKind`]s, the [`NpcKind`]s). Adding a kind to the game adds
//! its card to the drawer, as long as it is listed here.

use bevy::math::Vec2;
use bevy::math::{Vec3, Vec4};
use sukid_shared::city::{
    Ambient, AmbientSound, Awning, Bench, Clip, CouncilPalace, DropTower, Element, Fixture,
    FixtureGroup, FixtureKind, Fountain, LampKind, Lantern, Material, Module, ParkedTrain, Part,
    PartShape, Stall, TownHall, TrainingYard, Tree, tunnel::ModuleKind,
};
use sukid_shared::doors::DoorStyle;
use sukid_shared::npc::NpcKind;
use sukid_shared::props::PropKind;

/// A tab of the content drawer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Buildings,
    Scenery,
    Landmarks,
    Props,
    Items,
    Supplies,
    Creatures,
    Spawns,
    /// The metro's tunnel modules.
    Tunnels,
    /// Pieces to build with, as the fixtures broken apart are made of.
    Parts,
    /// What the map brings: its models and textures.
    Imported,
}

impl Category {
    /// Every tab, in the order of the drawer.
    pub const ALL: [Self; 11] = [
        Self::Buildings,
        Self::Scenery,
        Self::Landmarks,
        Self::Props,
        Self::Items,
        Self::Supplies,
        Self::Creatures,
        Self::Spawns,
        Self::Tunnels,
        Self::Parts,
        Self::Imported,
    ];

    /// What the tab is called.
    pub fn label(self) -> &'static str {
        match self {
            Self::Buildings => "Buildings",
            Self::Scenery => "Scenery",
            Self::Landmarks => "Landmarks",
            Self::Props => "Props",
            Self::Items => "Items",
            Self::Supplies => "Supplies",
            Self::Creatures => "Creatures",
            Self::Spawns => "Spawns",
            Self::Tunnels => "Tunnels",
            Self::Parts => "Parts",
            Self::Imported => "Imported",
        }
    }
}

/// How an entry is put on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// One click.
    Point,
    /// Two clicks, along one of the axes: the ends of a row of houses.
    Line,
    /// Two clicks: opposite corners.
    Rectangle,
    /// Only one per map, laid out for the town square: a click on its card adds it or removes it.
    Landmark,
}

/// A card of the content drawer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    HouseRow,
    Rooftops,
    TownHall,
    CouncilPalace,
    Tree,
    Lantern {
        lit: bool,
    },
    Bench,
    Stall(Awning),
    Fountain,
    Ground,
    Plaza,
    Boundaries,
    Horizon,
    DropTower,
    TrainingYard,
    Prop(PropKind),
    Creature(NpcKind),
    PlayerSpawn,
    /// A building or piece of street furniture of the game.
    Fixture(FixtureKind),
    /// A wall only players and creatures meet.
    Clip,
    /// A sound looping in one place.
    Ambient(AmbientSound),
    /// A tunnel module of the metro.
    Module(ModuleKind),
    /// A train standing on the rails.
    Train,
    /// A piece to build with (see [`PartCard`]).
    Part(PartCard),
    /// The `n`th model the map brings, placed as a static object.
    Model(u8),
    /// The `n`th texture the map brings: it paints the ground, or covers a model.
    Texture(u8),
}

/// The kinds of parts the drawer has a card for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartCard {
    /// A box of concrete, solid: a wall, a floor, a step.
    Block,
    /// A box that stops bodies, props and shots, not drawn.
    Collider,
    /// A flight of stairs as bodies walk it, not drawn: under steps drawn with blocks.
    Stairs,
    Door,
    Lamp,
    Perch,
    /// Water flowing: deadly, where a map would otherwise need an invisible wall.
    Water,
    /// The shell of a tunnel, straight or bent: what a module is made of.
    Shell,
    /// A rail: the path a train follows, drawn as a track.
    Rail,
    /// Where a tunnel module meets the next.
    Portal,
    /// Where a station's stairs come up through the ground.
    Opening,
    /// A great room above the ground, with an air of its own.
    Interior,
}

impl PartCard {
    pub const ALL: [Self; 12] = [
        Self::Block,
        Self::Collider,
        Self::Stairs,
        Self::Door,
        Self::Lamp,
        Self::Perch,
        Self::Water,
        Self::Shell,
        Self::Rail,
        Self::Portal,
        Self::Opening,
        Self::Interior,
    ];

    /// The part, standing on flat ground at `at`, facing `yaw`.
    fn part(self, at: Vec2, yaw: f32) -> Part {
        let (shape, middle) = match self {
            Self::Block => (
                PartShape::Box {
                    size: Vec3::new(2.0, 1.0, 0.3),
                    material: Material::Concrete,
                    faces: Default::default(),
                    tilt: Vec2::ZERO,
                    solid: true,
                },
                0.5,
            ),
            Self::Collider => (
                PartShape::Collider {
                    size: Vec3::new(2.0, 2.0, 0.3),
                    clip: false,
                },
                1.0,
            ),
            Self::Stairs => (
                PartShape::Slope {
                    size: Vec3::new(3.0, 0.3, 1.2),
                    rise: 1.7,
                },
                1.0,
            ),
            Self::Door => (
                PartShape::Door {
                    style: DoorStyle::Flat,
                    locked: false,
                    reverse: false,
                },
                0.0,
            ),
            Self::Lamp => (
                PartShape::Lamp {
                    kind: LampKind::Bulb,
                    intensity: 140_000.0,
                    range: 6.0,
                    flicker: false,
                },
                2.5,
            ),
            Self::Perch => (PartShape::Perch, 0.0),
            Self::Water => (
                PartShape::Water {
                    size: Vec3::new(20.0, 2.0, 8.0),
                    drop: 0.5,
                    speed: 3.0,
                },
                0.3,
            ),
            Self::Shell => (
                PartShape::Bore {
                    length: 20.0,
                    bend: 0.0,
                    lining: Material::Concrete,
                },
                0.0,
            ),
            Self::Rail => (
                PartShape::Rail {
                    length: 20.0,
                    bend: 0.0,
                },
                0.0,
            ),
            Self::Portal => (PartShape::Portal, 0.0),
            Self::Opening => (
                PartShape::Opening {
                    size: Vec3::new(6.0, 6.0, 4.0),
                },
                0.0,
            ),
            Self::Interior => (
                PartShape::Interior {
                    size: Vec3::new(20.0, 10.0, 20.0),
                    gap: Vec4::ZERO,
                },
                5.0,
            ),
        };
        Part {
            group: 0,
            at: Vec3::new(at.x, middle, at.y),
            yaw,
            shape,
        }
    }
}

impl Entry {
    /// Every card, in the order of the drawer.
    pub fn all() -> Vec<Self> {
        let mut entries = vec![
            Self::HouseRow,
            Self::Rooftops,
            Self::TownHall,
            Self::CouncilPalace,
            Self::Tree,
            Self::Lantern { lit: true },
            Self::Lantern { lit: false },
            Self::Bench,
            Self::Stall(Awning::Red),
            Self::Stall(Awning::Ochre),
            Self::Fountain,
            Self::Ground,
            Self::Plaza,
            Self::Boundaries,
            Self::Horizon,
            Self::DropTower,
            Self::TrainingYard,
            Self::Clip,
        ];
        entries.extend(FixtureKind::ALL.iter().map(|&kind| Self::Fixture(kind)));
        entries.extend(AmbientSound::ALL.map(Self::Ambient));
        entries.extend(PropKind::all().map(Self::Prop));
        entries.extend(NpcKind::ALL.map(Self::Creature));
        entries.push(Self::PlayerSpawn);
        entries.extend(ModuleKind::ALL.iter().map(|&kind| Self::Module(kind)));
        entries.push(Self::Train);
        entries.extend(PartCard::ALL.map(Self::Part));
        entries
    }

    /// The tab it is in.
    pub fn category(self) -> Category {
        match self {
            Self::HouseRow | Self::Rooftops | Self::TownHall | Self::CouncilPalace => {
                Category::Buildings
            }
            Self::Tree | Self::Lantern { .. } | Self::Bench | Self::Stall(_) | Self::Fountain => {
                Category::Scenery
            }
            Self::Fixture(kind) => match kind.group() {
                FixtureGroup::Building => Category::Buildings,
                FixtureGroup::Street | FixtureGroup::Yard | FixtureGroup::Nature => {
                    Category::Scenery
                }
                FixtureGroup::Backdrop => Category::Landmarks,
                FixtureGroup::Metro => Category::Tunnels,
            },
            Self::Ground
            | Self::Plaza
            | Self::Boundaries
            | Self::Horizon
            | Self::DropTower
            | Self::TrainingYard
            | Self::Clip
            | Self::Ambient(_) => Category::Landmarks,
            Self::Prop(PropKind::Item(_)) => Category::Items,
            Self::Prop(PropKind::Pickup(_)) => Category::Supplies,
            Self::Prop(_) => Category::Props,
            Self::Creature(_) => Category::Creatures,
            Self::PlayerSpawn => Category::Spawns,
            Self::Module(_) | Self::Train => Category::Tunnels,
            Self::Part(_) => Category::Parts,
            Self::Model(_) | Self::Texture(_) => Category::Imported,
        }
    }

    /// What the card says.
    pub fn label(self) -> String {
        match self {
            Self::HouseRow => "House row".into(),
            Self::Rooftops => "Rooftops".into(),
            Self::TownHall => "Town hall".into(),
            Self::CouncilPalace => "Council palace".into(),
            Self::Tree => "Tree".into(),
            Self::Lantern { lit: true } => "Lantern".into(),
            Self::Lantern { lit: false } => "Lantern (dark)".into(),
            Self::Bench => "Bench".into(),
            Self::Stall(Awning::Red) => "Stall (red)".into(),
            Self::Stall(Awning::Ochre) => "Stall (ochre)".into(),
            Self::Fountain => "Fountain".into(),
            Self::Ground => "Ground".into(),
            Self::Plaza => "Plaza".into(),
            Self::Boundaries => "Avenue ends".into(),
            Self::Horizon => "Horizon".into(),
            Self::DropTower => "Drop tower".into(),
            Self::TrainingYard => "Training yard".into(),
            Self::Fixture(kind) => kind.label().into(),
            Self::Clip => "Invisible wall".into(),
            Self::Ambient(sound) => format!("Sound: {}", sound.label()),
            Self::Prop(kind) => kind.definition().label.into(),
            Self::Creature(kind) => kind.definition().label.into(),
            Self::PlayerSpawn => "Player spawn".into(),
            Self::Module(kind) => kind.label().into(),
            Self::Train => "Train".into(),
            Self::Part(PartCard::Block) => "Block".into(),
            Self::Part(PartCard::Collider) => "Collider".into(),
            Self::Part(PartCard::Stairs) => "Stairs (walked)".into(),
            Self::Part(PartCard::Door) => "Door".into(),
            Self::Part(PartCard::Lamp) => "Lamp".into(),
            Self::Part(PartCard::Perch) => "Perch".into(),
            Self::Part(PartCard::Water) => "Flowing water".into(),
            Self::Part(PartCard::Shell) => "Tunnel shell".into(),
            Self::Part(PartCard::Rail) => "Rail".into(),
            Self::Part(PartCard::Portal) => "Tunnel portal".into(),
            Self::Part(PartCard::Opening) => "Opening in the ground".into(),
            Self::Part(PartCard::Interior) => "Great room".into(),
            Self::Model(n) => format!("Model {}", n + 1),
            Self::Texture(n) => format!("Texture {}", n + 1),
        }
    }

    /// What it is, and how to place it.
    pub fn hint(self) -> &'static str {
        match self {
            Self::HouseRow => {
                "Houses side by side along one street. Click both ends; F flips the side."
            }
            Self::Rooftops => "The plain roofs of a block of the city. Click two opposite corners.",
            Self::TownHall => "The great hall with its passage. Click where its front stands.",
            Self::CouncilPalace => "The palace with its spires. Click where its front stands.",
            Self::Tree => "A town tree, sized at random.",
            Self::Lantern { lit: true } => "A street lamp that really lights its surroundings.",
            Self::Lantern { lit: false } => {
                "A street lamp that doesn't light anything (lights are limited)."
            }
            Self::Bench => "A stone bench. Q and E turn it as you place it.",
            Self::Stall(_) => "A market stall with barrels and crates behind it.",
            Self::Fountain => "An octagonal fountain with birds' perches.",
            Self::Ground => "The road everywhere, and the relief of the terrain. A map needs it.",
            Self::Plaza => "The raised square of the town square, with its inlays and puddles.",
            Self::Boundaries => "Invisible walls at the ends of the town's avenues.",
            Self::Horizon => "The far hills and skyline around the map.",
            Self::DropTower => "A tower to fall from. Click where its staircase starts.",
            Self::TrainingYard => "Walls and ramps to practise on. Click where its middle stands.",
            Self::Fixture(kind) => kind.hint(),
            Self::Clip => {
                "A wall that stops players and creatures, not shots: the game doesn't draw it. \
                 Keep them out of where the terrain could be climbed. Q and E turn it."
            }
            Self::Ambient(_) => "A sound looping where it stands, louder the closer one is.",
            Self::Prop(PropKind::Item(_)) => "An item lying on the ground, for players to pick up.",
            Self::Prop(PropKind::Pickup(_)) => "Supplies, gone once they are taken.",
            Self::Prop(PropKind::Rockfall) => {
                "Fills a tunnel: nothing goes by until a barrel goes off beside it. Lift its middle 2.5 m \
                 over the tunnel's floor."
            }
            Self::Prop(PropKind::Telephone) => {
                "Calls the merchant to the nearest station. Its back against a wall: nothing moves it."
            }
            Self::Prop(PropKind::Breaker) => {
                "A store's main breaker, its back against a wall: whoever throws it gives power to the hall it is in \
                 (an Interior part), for good. That lights its lamps, raises its shutters and wakes its creatures."
            }
            Self::Prop(PropKind::Shutter) => {
                "Shuts a way 3.4 m wide and high: it rolls up once the hall it is in has power."
            }
            Self::Prop(PropKind::Fuse) => {
                "A fuse, heavy: dragged, and let go of before a fuse board, which holds it."
            }
            Self::Prop(PropKind::FuseBoard) => {
                "Holds a fuse, its back against a wall. A network's gate has its own, which feed what is around it: \
                 this one lights its own lamp."
            }
            Self::Prop(PropKind::GateLeaf) => {
                "A leaf of the sealed gate, which only a network's raises: this one shuts a way for good."
            }
            Self::Prop(PropKind::Upgrade(_)) => {
                "A kit, which whoever has none of its sort puts on for good."
            }
            Self::Prop(_) => "A physical object: players push, drag and climb it.",
            Self::Creature(_) => {
                "A creature standing here when the server starts. Q and E turn it as you place it."
            }
            Self::PlayerSpawn => "Where players appear (one is picked at random).",
            Self::Module(_) => {
                "A tunnel module: its entry where you click, its track leaving along its \
                 direction. Its portals meet any other module's. It stands at its own height, \
                 whatever the ground; Q and E turn it."
            }
            Self::Train => {
                "A train of the metro standing on the rails: its middle on the track nearest where \
                 you click, facing along it. Players walk in and out through its doors; its cars \
                 are in the inspector."
            }
            Self::Part(PartCard::Block) => {
                "A solid box: a wall, a floor, a step. Size it by its faces (Scale), choose its \
                 material in the inspector."
            }
            Self::Part(PartCard::Collider) => {
                "A box that stops bodies, props and shots without being drawn: a hitbox for a \
                 shape. The inspector makes it stop bodies only."
            }
            Self::Part(PartCard::Stairs) => {
                "How bodies walk a flight of stairs: a smooth slope, not drawn. Put it under steps \
                 drawn with blocks; it rises along its length."
            }
            Self::Part(PartCard::Door) => {
                "A door hung where you click (its hinge), closed along its direction: players \
                 open it with the pick-up button."
            }
            Self::Part(PartCard::Lamp) => {
                "A lamp: it lights what is around it when the map is built."
            }
            Self::Part(PartCard::Perch) => "Where a bird can land: on a roof's edge, a lamp.",
            Self::Part(PartCard::Water) => {
                "A river's rapids, or a waterfall when its drop is steep: whoever goes in deeper \
                 than a wade drowns. Nothing stops bodies at its edge."
            }
            Self::Part(PartCard::Shell) => {
                "The shell of a tunnel: its standard profile from where you click, along its \
                 direction. Its length, bend and lining are in the inspector; its ends meet any \
                 portal's opening."
            }
            Self::Part(PartCard::Rail) => {
                "A rail: the path trains follow from where you click (between the rails), along \
                 its direction, its length and bend in the inspector. Nothing of it collides."
            }
            Self::Part(PartCard::Interior) => {
                "The inside of a great building, its ground on the floor: another air and another light than the \
                 street's, and lamps that wait for the breaker standing in it. Without one, they are lit."
            }
            Self::Part(PartCard::Portal) => {
                "Where a tunnel module meets the next: on the floor in the middle of the opening, \
                 facing out. A module's entry is at its origin, facing -x."
            }
            Self::Part(PartCard::Opening) => {
                "Where a station's stairs come up through the ground: no terrain is drawn or \
                 collided over it, and creatures go through it, up its stairs along its direction."
            }
            Self::Model(_) => {
                "A model of the map: a static object, solid from its bounds. Q and E turn it."
            }
            Self::Texture(_) => {
                "A texture of the map: click to paint the ground with it, or choose it for a model."
            }
        }
    }

    /// How a click puts it on the map.
    pub fn gesture(self) -> Gesture {
        match self {
            Self::HouseRow => Gesture::Line,
            Self::Rooftops => Gesture::Rectangle,
            Self::Ground | Self::Plaza | Self::Boundaries | Self::Horizon => Gesture::Landmark,
            _ => Gesture::Point,
        }
    }

    /// The color of its card and of its marker, as sRGB.
    pub fn color(self) -> [u8; 3] {
        match self.category() {
            Category::Buildings => [214, 168, 112],
            Category::Scenery => [120, 176, 104],
            Category::Landmarks => [150, 150, 170],
            Category::Props => [190, 140, 90],
            Category::Items => [120, 170, 210],
            Category::Supplies => [220, 110, 100],
            Category::Creatures => [190, 130, 200],
            Category::Spawns => [100, 220, 220],
            Category::Tunnels => [150, 140, 120],
            Category::Parts => [200, 200, 210],
            Category::Imported => [230, 200, 120],
        }
    }

    /// The element a click at `at` builds, for the entries placed with one click, turned by `yaw`.
    pub fn element(self, at: Vec2, yaw: f32) -> Option<Element> {
        Some(match self {
            Self::Part(card) => Element::Part(card.part(at, yaw)),
            Self::Module(kind) => Element::Module(Module {
                kind,
                at,
                height: 0.0,
                yaw,
            }),
            Self::Train => Element::Train(ParkedTrain {
                at,
                height: 0.0,
                cars: 2,
                kind: sukid_shared::train::CarKind::Metro,
                dead: false,
            }),
            Self::TownHall => Element::TownHall(TownHall {
                at,
                yaw,
                scale: 1.0,
                height: 0.0,
            }),
            Self::CouncilPalace => Element::CouncilPalace(CouncilPalace {
                at,
                yaw,
                scale: 1.0,
                height: 0.0,
            }),
            Self::Tree => Element::Tree(Tree {
                at,
                yaw,
                scale: 1.0,
                height: 0.0,
            }),
            Self::Lantern { lit } => Element::Lantern(Lantern {
                at,
                lit,
                yaw,
                scale: 1.0,
                height: 0.0,
            }),
            Self::Bench => Element::Bench(Bench {
                at,
                yaw,
                scale: 1.0,
                height: 0.0,
            }),
            Self::Stall(awning) => Element::Stall(Stall {
                at,
                awning,
                yaw,
                scale: 1.0,
                height: 0.0,
            }),
            Self::DropTower => Element::DropTower(DropTower { at, height: 0.0 }),
            Self::TrainingYard => Element::TrainingYard(TrainingYard { at, height: 0.0 }),
            Self::Fountain => Element::Fountain(Fountain {
                at,
                yaw,
                scale: 1.0,
                height: 0.0,
            }),
            Self::Fixture(kind) => Element::Fixture(Fixture {
                kind,
                at,
                yaw,
                height: 0.0,
            }),
            Self::Clip => Element::Clip(Clip {
                at,
                yaw,
                scale: 1.0,
                height: 0.0,
                size: Vec3::new(8.0, 12.0, 0.5),
            }),
            Self::Ambient(sound) => Element::Ambient(Ambient {
                sound,
                at,
                height: 1.5,
            }),
            _ => return None,
        })
    }

    /// The element of a landmark.
    pub fn landmark(self) -> Option<Element> {
        match self {
            Self::Ground => Some(Element::Ground),
            Self::Plaza => Some(Element::Plaza),
            Self::Boundaries => Some(Element::Boundaries),
            Self::Horizon => Some(Element::Horizon),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_the_game_has_a_card() {
        let entries = Entry::all();
        for kind in PropKind::all() {
            assert!(entries.contains(&Entry::Prop(kind)), "{kind:?}");
        }
        for kind in NpcKind::ALL {
            assert!(entries.contains(&Entry::Creature(kind)), "{kind:?}");
        }
        assert!(entries.contains(&Entry::PlayerSpawn));
    }

    #[test]
    fn every_card_belongs_to_a_tab_and_is_named() {
        for entry in Entry::all() {
            assert!(Category::ALL.contains(&entry.category()));
            assert!(!entry.label().is_empty() && !entry.hint().is_empty());
        }
    }

    #[test]
    fn cards_build_what_they_say() {
        let at = Vec2::new(3.0, -4.0);
        for entry in Entry::all() {
            match entry.gesture() {
                Gesture::Point => assert_eq!(
                    entry.element(at, 0.0).is_some(),
                    !matches!(
                        entry,
                        Entry::Prop(_) | Entry::Creature(_) | Entry::PlayerSpawn
                    ),
                    "{entry:?}"
                ),
                Gesture::Landmark => assert!(entry.landmark().is_some(), "{entry:?}"),
                Gesture::Line | Gesture::Rectangle => assert!(entry.element(at, 0.0).is_none()),
            }
        }
    }
}
