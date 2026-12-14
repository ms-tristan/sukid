//! Petting, as the "pet the cat" meme shows it: at each pat, a cartoon hand comes down on the
//! creature's head, which squashes and widens under it, then springs back, with a soft pat.
//!
//! The meme's GIF is ten frames of 20 ms. At frame `f`, the squeeze is `f` for the first half and
//! `10 - f` for the second, and the picture is drawn `0.8 + 0.02 × squeeze` wide and
//! `0.8 - 0.05 × squeeze` high, on its bottom edge. Each pat here is those ten frames, stepped like
//! the GIF, the creature at its feet in place of the picture.

use super::super::camera::PlayerCamera;
use super::super::render::{Lighting, RetroMaterial, RetroWorld};
use super::super::textures::{Texture, TextureLibrary};
use super::{Figure, NpcVisuals};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use sukid_shared::npc::{Npc, NpcKind, Pats};

/// The frames of a pat, and how long each one lasts, in seconds.
const FRAMES: u32 = 10;
const FRAME_TIME: f32 = 0.02;
/// The size of the hand, in meters, and how far it hovers over the head before it comes down.
const HAND_SIZE: f32 = 0.3;
const HAND_LIFT: f32 = 0.03;
/// The hand is drawn this much closer to the camera than the head: in front of it, never in it.
const HAND_FORWARD: f32 = 0.15;
/// Pats that arrive at once are played one after the other, this many at most.
const MAX_QUEUED: u16 = 4;
/// A cat purrs under the pats, now and then: this long apart at least, in seconds.
const PURR_EVERY: f32 = 1.4;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<HandAssets>();
    app.add_systems(
        Update,
        (give_hands, pat).chain().run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        PostUpdate,
        squish
            .after(super::super::PresentationSystems::Camera)
            .before(TransformSystems::Propagate)
            .run_if(in_state(AppState::InGame)),
    );
}

#[derive(Resource)]
struct HandAssets {
    quad: Handle<Mesh>,
    material: Handle<RetroMaterial>,
}

impl FromWorld for HandAssets {
    fn from_world(world: &mut World) -> Self {
        let texture = world.resource::<TextureLibrary>().get(Texture::Hand);
        let quad = world
            .resource_mut::<Assets<Mesh>>()
            .add(Rectangle::from_length(HAND_SIZE));
        // Cut out along the drawing, at full brightness like the meme's.
        let material = world
            .resource::<RetroWorld>()
            .material(Color::WHITE, Lighting::Fullbright)
            .with_texture(Some(texture))
            .with_alpha_mode(AlphaMode::Mask(0.5));
        let material = world.resource_mut::<Assets<RetroMaterial>>().add(material);
        Self { quad, material }
    }
}

/// The pats shown on a creature.
#[derive(Component, Debug)]
struct Petting {
    /// The count of pats last seen.
    seen: u16,
    /// Pats to show after the current one.
    queued: u16,
    /// How long the current pat has lasted, in seconds.
    pat: Option<f32>,
    /// When it last purred, in seconds of the clock.
    purred: f32,
    hand: Entity,
}

impl Petting {
    /// The frame of the meme the current pat is at.
    fn frame(&self) -> Option<u32> {
        self.pat
            .map(|elapsed| ((elapsed / FRAME_TIME) as u32).min(FRAMES - 1))
    }
}

/// How much the meme squeezes the picture at a frame, from 0 to 5.
fn squeeze(frame: u32) -> f32 {
    let half = FRAMES / 2;
    (if frame < half { frame } else { FRAMES - frame }) as f32
}

/// How much wider and how much lower the creature is at a frame, compared to the first.
fn scale(frame: u32) -> Vec2 {
    let squeeze = squeeze(frame);
    Vec2::new(0.8 + 0.02 * squeeze, 0.8 - 0.05 * squeeze) / 0.8
}

/// Gives each creature that can be petted a hand, hidden until it's petted.
fn give_hands(
    creatures: Query<(Entity, &Pats), (With<NpcVisuals>, Without<Petting>)>,
    assets: Res<HandAssets>,
    mut commands: Commands,
) {
    for (entity, pats) in &creatures {
        let hand = commands
            .spawn((
                Name::new("Petting hand"),
                ChildOf(entity),
                Mesh3d(assets.quad.clone()),
                MeshMaterial3d(assets.material.clone()),
                Transform::default(),
                Visibility::Hidden,
            ))
            .id();
        // What happened before we could see the creature isn't shown.
        commands.entity(entity).insert(Petting {
            seen: pats.0,
            queued: 0,
            pat: None,
            purred: f32::MIN,
            hand,
        });
    }
}

/// Starts a pat for each new one, one after the other, with its sound.
fn pat(
    time: Res<Time>,
    camera: Option<Single<&Transform, With<PlayerCamera>>>,
    mut creatures: Query<(&Npc, &Pats, &Transform, &mut Petting)>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs();
    for (npc, pats, transform, mut petting) in &mut creatures {
        let new = pats.0.wrapping_sub(petting.seen);
        petting.seen = pats.0;
        petting.queued = (petting.queued + new.min(MAX_QUEUED)).min(MAX_QUEUED);
        if let Some(elapsed) = &mut petting.pat {
            *elapsed += time.delta_secs();
        }
        let over = petting
            .pat
            .is_none_or(|elapsed| elapsed >= FRAMES as f32 * FRAME_TIME);
        if !over {
            continue;
        }
        if petting.queued == 0 {
            petting.pat = None;
            continue;
        }
        petting.queued -= 1;
        petting.pat = Some(0.0);
        let at = transform.translation;
        let volume = camera
            .as_ref()
            .map_or(1.0, |camera| distance_volume(camera.translation, at));
        commands.trigger(PlaySound::new(SoundEffect::Pat).with_volume(volume).at(at));
        if npc.kind == NpcKind::Cat && now - petting.purred > PURR_EVERY {
            petting.purred = now;
            commands.trigger(
                PlaySound::new(SoundEffect::CatPurr)
                    .with_volume(volume * 0.8)
                    .at(at),
            );
        }
    }
}

/// Squashes the petted creature, and brings the hand down on its head, facing the camera.
fn squish(
    camera: Single<&Transform, With<PlayerCamera>>,
    creatures: Query<(&Npc, &Transform, &Petting, Option<&Figure>), Without<PlayerCamera>>,
    mut transforms: Query<(&mut Transform, &mut Visibility), (Without<PlayerCamera>, Without<Npc>)>,
) {
    for (npc, transform, petting, figure) in &creatures {
        let frame = petting.frame();
        let scale = frame.map_or(Vec2::ONE, scale);
        if let Some(Figure(figure)) = figure
            && let Ok((mut figure, _)) = transforms.get_mut(*figure)
        {
            // Its feet stay on the ground: the figure's origin is there.
            figure.scale = Vec3::new(scale.x, scale.y, scale.x);
        }
        let Ok((mut hand, mut visibility)) = transforms.get_mut(petting.hand) else {
            continue;
        };
        visibility.set_if_neq(if frame.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        // On the top of the head, as low as the head is squashed.
        let skeleton = npc.kind.definition().skeleton;
        let head = skeleton.head();
        let top = Vec3::from(head.rest().translation)
            + Vec3::Y * head.definition().shape.bounding_radius();
        let lift = HAND_LIFT * (1.0 - squeeze(frame.unwrap_or(0)) / 5.0);
        let on_head = Vec3::new(top.x, top.y * scale.y + lift + HAND_SIZE * 0.3, top.z);
        let world = transform.transform_point(on_head);
        let towards_camera = (camera.translation - world).normalize_or_zero();
        let world = world + towards_camera * HAND_FORWARD;
        hand.translation = transform.rotation.inverse() * (world - transform.translation);
        // A sprite: it faces the camera, upright on the screen.
        hand.rotation = transform.rotation.inverse() * camera.rotation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pats_squash_and_widen_like_the_meme() {
        let squeezes: Vec<f32> = (0..FRAMES).map(squeeze).collect();
        assert_eq!(squeezes, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 4.0, 3.0, 2.0, 1.0]);
        assert_eq!(scale(0), Vec2::ONE);
        // At its lowest: 100 by 61 pixels of a picture first 89 by 89, in the meme's 112.
        let lowest = scale(5);
        assert!((lowest.x - 0.9 / 0.8).abs() < 1e-6);
        assert!((lowest.y - 0.55 / 0.8).abs() < 1e-6);
    }
}
