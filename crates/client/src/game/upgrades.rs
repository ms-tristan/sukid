//! What robots are improved with (see [`sukid_shared::upgrades`]), as it lies for sale and as it is worn: the same
//! pieces, drawn on a robot whose arms are out (`kits.py` in `tools/blender/fixtures/models/`), each hung on its bone,
//! which its body keeps as it falls.

use super::corpses::CorpseModel;
use super::handcar::{Piece, piece};
use super::players::GestureBones;
use super::switches::play;
use super::trains::TrainModels;
use crate::AppState;
use crate::audio::SoundEffect;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use core::f32::consts::{FRAC_PI_2, PI};
use sukid_shared::player::SIZE;
use sukid_shared::protocol::PlayerId;
use sukid_shared::ragdoll::Remains;
use sukid_shared::upgrades::{Upgrade, Upgrades};

/// A piece of a kit, the bone it rides, where it hangs from on the robot's model as its arms are out, in meters, and
/// how far it is turned round there.
type Hung = (Piece, &'static str, Vec3, f32);

/// The way a robot's left foot points, outwards.
const SPLAYED: f32 = 0.205;
const LEFT_FOOT: Vec3 = Vec3::new(0.1245, -0.9929, -0.0504);
const RIGHT_FOOT: Vec3 = Vec3::new(-0.1245, -0.9929, -0.0504);

const fn worn(kit: Upgrade) -> &'static [Hung] {
    use Piece::{Cuirass, Pack, Pauldron, Ram, Sole, Toe};
    const FEET: [Hung; 4] = [
        (Sole, "LeftFoot", LEFT_FOOT, SPLAYED),
        (Toe, "LeftToeBase", LEFT_FOOT, SPLAYED),
        (Sole, "RightFoot", RIGHT_FOOT, -SPLAYED),
        (Toe, "RightToeBase", RIGHT_FOOT, -SPLAYED),
    ];
    const ARMS: [Hung; 2] = [
        (Ram, "LeftForeArm", Vec3::new(0.4406, 0.574, -0.1047), 0.0),
        (Ram, "RightForeArm", Vec3::new(-0.4337, 0.574, -0.0415), PI),
    ];
    const BACK: [Hung; 1] = [(Pack, "Spine1", Vec3::new(0.0, 0.2589, -0.1976), 0.0)];
    const CHEST: [Hung; 3] = [
        (Cuirass, "Spine2", Vec3::new(0.0, 0.5138, 0.0), 0.0),
        (Pauldron, "LeftArm", Vec3::new(0.1749, 0.574, -0.1047), 0.0),
        (Pauldron, "RightArm", Vec3::new(-0.1749, 0.574, -0.0415), PI),
    ];
    match kit {
        Upgrade::QuietFeet => &FEET,
        Upgrade::StrongArms => &ARMS,
        Upgrade::BigBattery => &BACK,
        Upgrade::Armour => &CHEST,
    }
}

/// On a player or a body: the kits its model wears.
#[derive(Component)]
struct Wearing(Upgrades);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, wear.run_if(in_state(AppState::InGame)));
}

/// Draws a kit as it lies for sale, around its middle, as big as it is worn.
pub(super) fn draw(on: &mut ChildSpawnerCommands, models: &TrainModels, kit: Upgrade) {
    let mut lay = |drawn: Piece, at: Vec3, turn: Quat| {
        let at = Transform::from_translation(at * SIZE).with_rotation(turn);
        piece(on, models, drawn, at.with_scale(Vec3::splat(SIZE)));
    };
    let around = Quat::from_rotation_y;
    match kit {
        // Stood on their heels: flat, a ticket hides them.
        Upgrade::QuietFeet => {
            let stood = around(PI) * Quat::from_rotation_x(-FRAC_PI_2);
            for x in [-0.082, 0.082] {
                let at = stood * Vec3::new(x, -0.064, -0.082);
                lay(Piece::Sole, at, stood);
                lay(Piece::Toe, at, stood);
            }
        }
        Upgrade::StrongArms => {
            for z in [-0.075, 0.075] {
                lay(Piece::Ram, Vec3::new(-0.13, -0.02, z), Quat::IDENTITY);
            }
        }
        // Its gauge to who looks.
        Upgrade::BigBattery => lay(Piece::Pack, Vec3::Y * -0.02, around(PI)),
        Upgrade::Armour => {
            let heart = Vec3::new(0.0, -0.015, -0.035);
            lay(Piece::Cuirass, heart, Quat::IDENTITY);
            // Its arms hanging.
            for (side, turn) in [(1.0, 0.0), (-1.0, PI)] {
                let shoulder = heart + Vec3::new(side * 0.175, 0.06, -0.06);
                let hangs = Quat::from_rotation_z(-side * 1.1) * around(turn);
                lay(Piece::Pauldron, shoulder, hangs);
            }
        }
    }
}

/// Hangs its kits on whoever has some, once its model is there: a player, or its body. One just put on is heard.
#[allow(clippy::type_complexity)]
fn wear(
    players: Query<(Entity, &PlayerId, &Upgrades, Option<&Wearing>), With<GestureBones>>,
    bodies: Query<(Entity, &CorpseModel), Without<Wearing>>,
    models: Res<TrainModels>,
    poses: Res<Assets<SkinnedMeshInverseBindposes>>,
    skins: Query<&SkinnedMesh>,
    children: Query<&Children>,
    names: Query<&Name>,
    places: Query<&GlobalTransform>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut commands: Commands,
) {
    if !models.are_ready() {
        return;
    }
    let mut hang = |model: Entity, kits: Upgrades, has: Upgrades| {
        let skin = (children.iter_descendants(model)).find_map(|part| skins.get(part).ok());
        let Some((skin, poses)) =
            skin.and_then(|skin| Some((skin, poses.get(&skin.inverse_bindposes)?)))
        else {
            return;
        };
        let new = Upgrade::ALL
            .into_iter()
            .filter(|kit| kits.has(*kit) && !has.has(*kit));
        for &(drawn, bone, at, turn) in new.flat_map(worn) {
            let is_it = |joint: &Entity| {
                let name = names.get(*joint).ok();
                name.and_then(|name| name.strip_prefix("mixamorig:")) == Some(bone)
            };
            let Some(joint) = skin.joints.iter().position(is_it) else {
                continue;
            };
            // From the space of its model to the bone's.
            let hangs = Mat4::from_rotation_translation(Quat::from_rotation_y(turn), at);
            let hangs = Transform::from_matrix(poses[joint] * hangs);
            (commands.entity(skin.joints[joint]))
                .with_children(|bone| piece(bone, &models, drawn, hangs));
        }
        commands.entity(model).insert(Wearing(kits));
    };
    let mut heard: Vec<&GlobalTransform> = Vec::new();
    for (player, _, &kits, wearing) in &players {
        let has = wearing.map(|wearing| wearing.0);
        if has == Some(kits) {
            continue;
        }
        hang(player, kits, has.unwrap_or_default());
        heard.extend(has.and_then(|_| places.get(player).ok()));
    }
    for (model, CorpseModel(corpse)) in &bodies {
        let Remains::Player(of) = corpse.of else {
            continue;
        };
        let kits = (players.iter()).find_map(|(_, id, kits, _)| (id.0 == of).then_some(*kits));
        hang(model, kits.unwrap_or_default(), Upgrades::default());
    }
    for at in heard {
        let chest = at.translation() + Vec3::Y;
        play(
            &mut commands,
            &listener,
            SoundEffect::MerchantRatchet,
            chest,
            1.2,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The names of the robot's bones, from its file's JSON chunk.
    fn bones() -> String {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/models/characters/robot.glb");
        let bytes = std::fs::read(file).unwrap();
        let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        String::from_utf8(bytes[20..20 + length].to_vec()).unwrap()
    }

    #[test]
    fn every_kit_hangs_on_bones_the_robot_has() {
        let bones = bones();
        for kit in Upgrade::ALL {
            assert!(!worn(kit).is_empty(), "{kit:?}");
            for (_, bone, ..) in worn(kit) {
                assert!(bones.contains(&format!("\"mixamorig:{bone}\"")), "{bone}");
            }
        }
    }
}
