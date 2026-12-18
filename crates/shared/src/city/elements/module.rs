//! A tunnel module placed in a map (see [`crate::city::tunnel`]).

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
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

    /// Whether `p` (in the world) is within a meter of the box around everything the module is
    /// made of: down in it, for whoever asks how it sounds and looks there.
    ///
    /// shortcut: a bend's box holds more than its bore; test the shells if the surface above a
    /// tunnel ever falls inside one.
    pub fn contains(&self, p: Vec3) -> bool {
        let offset = p - self.pivot();
        let flat = crate::city::turn_by(Vec2::new(offset.x, offset.z), -self.yaw);
        let local = Vec3::new(flat.x, offset.y, flat.y);
        let (min, max) = self.kind.extent();
        local.cmpge(min - Vec3::ONE).all() && local.cmple(max + Vec3::ONE).all()
    }

    /// The height of the bottom of the box of [`Self::contains`]: the lowest a body down in it
    /// can fall.
    pub fn bottom(&self) -> f32 {
        self.height + self.kind.extent().0.y - 1.0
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
        for part in self.kind.parts() {
            let part = part.placed(pivot, self.yaw);
            // What comes up over the ground (a station's entrance) is lit as the surface is.
            let (center, half, _) = part.bounds();
            let top = center.y + half.y;
            b.underground(b.ground_at(center.xz()).is_none_or(|ground| top < ground));
            part.build(b);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::tunnel::heading;

    #[test]
    fn a_module_contains_its_track_not_the_ground_above() {
        let module = Module {
            kind: ModuleKind::StraightShort,
            at: Vec2::new(30.0, -12.0),
            height: 5.0,
            yaw: 1.1,
        };
        let middle = module.pivot() + heading(module.yaw) * 10.0 + Vec3::Y * 1.7;
        assert!(module.contains(middle));
        assert!(!module.contains(middle + Vec3::Y * 20.0));
        assert!(!module.contains(module.pivot() - heading(module.yaw) * 5.0));
    }
}
