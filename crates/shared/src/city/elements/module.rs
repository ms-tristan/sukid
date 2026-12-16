//! A tunnel module placed in a map (see [`crate::city::tunnel`]).

use bevy::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::Build;
use crate::city::builder::CityBuilder;
use crate::city::tunnel::{Course, ModuleKind, Portal, Stretch};

/// A tunnel module, its entry portal at `at` on the ground plane and `height` meters up (not above
/// the ground: a tunnel runs at its own level, whatever the relief over it), facing away from
/// `yaw`: its track leaves the entry along `yaw`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Module {
    pub kind: ModuleKind,
    pub at: Vec2,
    #[serde(default)]
    pub height: f32,
    #[serde(default)]
    pub yaw: f32,
}

impl Module {
    /// Where its entry is, in the world.
    pub fn pivot(&self) -> Vec3 {
        Vec3::new(self.at.x, self.height, self.at.y)
    }

    /// Where it meets other modules, in the world, its entry first.
    pub fn portals(&self) -> Vec<Portal> {
        self.kind
            .portals()
            .into_iter()
            .map(|portal| {
                let flat = crate::city::turn_by(Vec2::new(portal.at.x, portal.at.z), self.yaw);
                Portal {
                    at: Vec3::new(flat.x, portal.at.y, flat.y) + self.pivot(),
                    yaw: portal.yaw + self.yaw,
                }
            })
            .collect()
    }

    /// The paths of its track, in the world.
    pub fn rails(&self) -> Vec<Stretch> {
        self.kind
            .rails()
            .into_iter()
            .map(|rail| rail.placed(self.pivot(), self.yaw))
            .collect()
    }

    /// The module placed so that its entry meets `portal` (another's exit): the two face each
    /// other, on the same spot.
    pub fn joined_to(kind: ModuleKind, portal: Portal) -> Self {
        Self {
            kind,
            at: Vec2::new(portal.at.x, portal.at.z),
            height: portal.at.y,
            yaw: portal.yaw,
        }
    }
}

impl Build for Module {
    fn build(&self, b: &mut CityBuilder) {
        let pivot = self.pivot();
        b.underground(true);
        for part in self.kind.parts() {
            part.placed(pivot, self.yaw).build(b);
        }
        b.underground(false);
        // A station's platform runs its whole length, between its portals.
        if self.kind.course() == Course::Station
            && let [entry, exit] = self.portals()[..]
        {
            b.stop((entry.at + exit.at) / 2.0);
        }
    }
}
