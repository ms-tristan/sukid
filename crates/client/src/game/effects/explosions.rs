//! Barrels and vehicles going off, as the server's [`Explosion`] messages tell: a flash that lights the
//! place, a ball of fire, soot, debris, and what is heard and felt of them.

use super::super::camera::{CameraShake, PlayerCamera};
use super::super::decals::Decal;
use super::super::players::LocalPlayer;
use super::super::rumble::Rumble;
use super::*;
use crate::audio::{PlaySound, SoundEffect};
use lightyear::prelude::MessageReceiver;
use lightyear::prelude::client::Client;
use sukid_shared::explosions::{BLAST_RADIUS, Explosion};
use sukid_shared::props::PropKind;

/// An explosion is heard this far, in meters, louder than the rest.
const EXPLOSION_HEARING: f32 = 120.0;
/// Within this distance, an explosion shakes the camera, and a gamepad, in meters.
const SHAKE_DISTANCE: f32 = BLAST_RADIUS * 4.0;
/// How long a blast's scorch mark stays, in seconds.
const SCORCH_LIFETIME: f32 = 40.0;
/// How bright a blast lights the place, compared to a street lamp, how far, in meters, and for how long, in
/// seconds.
const GLARE: Glare = Glare {
    brightness: 9.0,
    range: 26.0,
    burns: 0.0,
    dies: 0.45,
    white: false,
};

impl Effects<'_, '_> {
    /// A barrel going off at `at`: a flash, a ball of fire, a column of soot, pieces of the barrel
    /// and sparks flying, and a scorch mark left on the ground.
    pub fn explosion(&mut self, at: Vec3) {
        self.light(at + Vec3::Y * 0.6, GLARE, None);
        self.spawn_sprite(
            at,
            Sprite::new(Look::Flash, (BLAST_RADIUS * 0.9, BLAST_RADIUS * 1.1), 0.12),
        );
        for _ in 0..7 {
            let offset = self.scatter(Vec3::Y * 0.4, 1.0) * self.rng().range(0.2, 0.9);
            let rng = self.rng();
            let (lifetime, spin, spin_speed, size) = (
                rng.range(0.35, 0.6),
                rng.range(0.0, TAU),
                rng.range(-2.0, 2.0),
                rng.range(1.2, 2.0),
            );
            self.spawn_sprite(
                at + offset,
                Sprite {
                    velocity: offset * 3.0 + Vec3::Y * 1.5,
                    drag: 3.0,
                    spin,
                    spin_speed,
                    ..Sprite::new(Look::Fire, (size, size * 1.9), lifetime)
                },
            );
        }
        for _ in 0..12 {
            let velocity = self.scatter(Vec3::Y, 0.9) * self.rng().range(1.0, 4.0);
            let lifetime = self.rng().range(2.2, 4.0);
            let size = self.rng().range(1.0, 1.8);
            let spin = self.rng().range(0.0, TAU);
            self.spawn_sprite(
                at + velocity * 0.15,
                Sprite {
                    velocity,
                    acceleration: Vec3::Y * 1.2,
                    drag: 1.2,
                    spin,
                    spin_speed: 0.4,
                    ..Sprite::new(Look::Soot, (size, size * 2.6), lifetime)
                },
            );
        }
        for _ in 0..14 {
            let velocity = self.scatter(Vec3::Y * 0.6, 1.0) * self.rng().range(5.0, 14.0);
            let lifetime = self.rng().range(0.25, 0.6);
            self.spawn_sprite(
                at,
                Sprite {
                    velocity,
                    acceleration: Vec3::NEG_Y * GRAVITY,
                    drag: 0.5,
                    ..Sprite::new(Look::Spark, (0.12, 0.06), lifetime)
                },
            );
        }
        for index in 0..10 {
            let velocity = self.scatter(Vec3::Y * 0.8, 1.0) * self.rng().range(4.0, 11.0);
            let material = self.assets.debris[usize::from(index % 4 == 0)].clone();
            let chunk = self.assets.chunk.clone();
            self.throw(at, velocity, 12.0, (chunk, material));
        }
        let yaw = self.rng().range(0.0, TAU);
        let scorch = self.assets.scorch.clone();
        let mark = self.decals.decal(
            &self.arena,
            scorch,
            at,
            yaw,
            Decal::new(BLAST_RADIUS * 0.5, SCORCH_LIFETIME),
        );
        self.commands.spawn(mark);
    }

    fn collapse(&mut self, transform: Transform) {
        let half = PropKind::Rockfall.definition().shape.size() / 2.0;
        for index in 0..60 {
            let spot = Vec3::new(
                self.rng().range(-1.0, 1.0),
                self.rng().range(-1.0, 0.9),
                self.rng().range(-0.9, 0.9),
            );
            let at = transform.transform_point(spot * half);
            let away = transform.rotation * Vec3::X * spot.x.signum();
            if index % 2 == 0 {
                let velocity = self.scatter(away * 0.8, 0.7) * self.rng().range(1.5, 6.0);
                let rock = (self.assets.chunk.clone(), self.assets.chip.1.clone());
                self.throw(at, velocity, 9.0, rock);
                continue;
            }
            let velocity = self.scatter(away, 0.8) * self.rng().range(0.6, 3.0);
            let (lifetime, size, spin) = (
                self.rng().range(2.5, 5.5),
                self.rng().range(0.9, 1.7),
                self.rng().range(0.0, TAU),
            );
            self.spawn_sprite(
                at,
                Sprite {
                    velocity,
                    acceleration: Vec3::Y * 0.05,
                    drag: 1.1,
                    spin,
                    spin_speed: 0.2,
                    ..Sprite::new(Look::Dust, (size, size * 2.4), lifetime)
                },
            );
        }
    }
}

/// A rockfall gone, where it was.
#[derive(Message, Clone, Copy, Debug)]
pub(super) struct Collapsed(Transform);

pub(super) fn tell_collapses(
    trigger: On<Remove<PropKind>>,
    props: Query<(&PropKind, &Transform)>,
    mut collapsed: MessageWriter<Collapsed>,
) {
    if let Ok((PropKind::Rockfall, transform)) = props.get(trigger.entity) {
        collapsed.write(Collapsed(*transform));
    }
}

/// The rocks of the rockfalls cleared fly and roll, and their dust hides the tunnel a while.
pub(super) fn show_collapses(mut collapsed: MessageReader<Collapsed>, mut effects: Effects) {
    for Collapsed(transform) in collapsed.read() {
        effects.collapse(*transform);
    }
}

/// Shows, makes heard and makes felt the explosions the server tells about.
pub(super) fn receive_explosions(
    mut receivers: Query<&mut MessageReceiver<Explosion>, With<Client>>,
    camera: Option<Single<&Transform, With<PlayerCamera>>>,
    player: Query<&Transform, LocalPlayer>,
    mut shake: ResMut<CameraShake>,
    mut effects: Effects,
) {
    for mut receiver in &mut receivers {
        for Explosion { position } in receiver.receive() {
            effects.explosion(position);
            let listener = camera
                .as_ref()
                .map_or(position, |camera| camera.translation);
            let volume = (1.0 - listener.distance(position) / EXPLOSION_HEARING).max(0.0);
            if volume > 0.0 {
                effects.commands.trigger(
                    PlaySound::new(SoundEffect::Explosion)
                        .with_volume(volume)
                        .at(position),
                );
            }
            // Felt by the player, from where it stands.
            let felt_from = player
                .single()
                .map_or(listener, |player| player.translation);
            let felt = (1.0 - felt_from.distance(position) / SHAKE_DISTANCE).max(0.0);
            if felt > 0.0 {
                shake.add(felt);
                effects.commands.trigger(Rumble::Blast(felt));
            }
        }
    }
}
