//! Dying, as the local player sees it: the world fades to sepia under a big title saying what
//! happened, how long the player waits, then which button brings it back; getting hurt flushes
//! the picture red.
//!
//! The server decides both (see [`sukid_shared::life`]): this only shows the replicated
//! [`Health`] and [`Life`] of the local player.

use super::players::LocalPlayer;
use super::rumble::Rumble;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use crate::gamepad::{ActiveGamepad, PadStyle};
use crate::screen::ScreenEffects;
use crate::settings::{Action, Settings};
use crate::ui::{self, DISPLAY_FONT, palette};
use bevy::math::ops;
use bevy::prelude::*;
use lightyear::frame_interpolation::FrameInterpolationSystems;
use lightyear::prediction::correction::PreviousVisual;
use lightyear::prelude::LocalTimeline;
use sukid_shared::config::TICK_RATE_HZ;
use sukid_shared::items::ItemKind;
use sukid_shared::life::{DeathCause, Life};
use sukid_shared::npc::NpcKind;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Heading, Health, Position};

/// How fast the world fades out when the player dies, and back when it comes back, per second.
const DEATH_FADE_IN: f32 = 1.6;
const DEATH_FADE_OUT: f32 = 4.0;
/// How long the red of a wound lasts, in seconds, and how red the worst one is.
const HURT_DURATION: f32 = 0.45;
const MAX_HURT: f32 = 0.8;
/// The damage that flushes the picture fully red, in health points.
const FULL_HURT_DAMAGE: f32 = 40.0;
/// How the title comes in: it shrinks from this size to its own, in this many seconds.
const TITLE_SIZE: f32 = 64.0;
const TITLE_ZOOM: f32 = 1.6;
const TITLE_SETTLE: f32 = 0.35;
const TITLE_COLOR: Color = Color::srgb(0.86, 0.16, 0.10);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_death_screen);
    app.add_systems(OnExit(AppState::InGame), reset_effects);
    app.add_systems(
        Update,
        (feel_wounds, show_death).run_if(in_state(AppState::InGame)),
    );
    // Before the correction of the predicted position is measured (after frame interpolation).
    app.add_systems(
        PostUpdate,
        cut_to_respawn.before(FrameInterpolationSystems::Interpolate),
    );
}

#[derive(Component)]
struct DeathScreen;

#[derive(Component)]
struct DeathTitle;

#[derive(Component)]
struct DeathCaption;

#[derive(Component)]
struct RespawnCountdown;

fn spawn_death_screen(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(AppState::InGame),
        DeathScreen,
        // In the upper third: the camera looks at the body, in the middle of the picture.
        Node {
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::FlexStart,
            padding: UiRect::top(px(72)),
            row_gap: px(6),
            ..ui::screen()
        },
        Visibility::Hidden,
        children![
            (
                DeathTitle,
                Text::new("LIGHTS OUT"),
                TextFont {
                    font: DISPLAY_FONT.into(),
                    font_size: FontSize::Px(TITLE_SIZE),
                    ..default()
                },
                TextColor(TITLE_COLOR),
                ui::text_shadow(3.0),
            ),
            (
                DeathCaption,
                Text::new(""),
                TextFont::from_font_size(17.0),
                TextColor(palette::TEXT),
            ),
            (RespawnCountdown, ui::caption(""), ui::GlyphText::default()),
        ],
    ));
}

fn reset_effects(mut effects: ResMut<ScreenEffects>) {
    *effects = ScreenEffects::default();
}

/// What killed the player, in a few words.
fn describe(cause: DeathCause) -> String {
    match cause {
        DeathCause::Fall => "You hit the ground too hard".into(),
        DeathCause::Crushed(PropKind::Body(_)) => "Flattened by a body".into(),
        DeathCause::Crushed(kind) => {
            format!("Flattened by a {}", kind.definition().label.to_lowercase())
        }
        DeathCause::Killed { item, .. } => match item {
            ItemKind::Bat => "Beaten down with a bat".into(),
            ItemKind::Hammer => "Hammered flat".into(),
            ItemKind::Pistol => "Shot down".into(),
            ItemKind::Rifle => "Gunned down".into(),
            // Paint hurts nobody: only what it hit before can have killed.
            ItemKind::Spray(_) => "Sprayed".into(),
        },
        DeathCause::Exploded => "Blown to pieces".into(),
        DeathCause::Drowned => "Swept away by the river".into(),
        DeathCause::Smashed => "Smashed at full speed".into(),
        DeathCause::Attacked(NpcKind::Zombie) => "Mauled by a zombie".into(),
        DeathCause::Attacked(kind) => {
            format!("Attacked by a {}", kind.definition().label.to_lowercase())
        }
    }
}

/// Shows the death screen while the local player is dead, and fades the world accordingly.
fn show_death(
    time: Res<Time>,
    timeline: Res<LocalTimeline>,
    player: Query<&Life, LocalPlayer>,
    screen: Single<&mut Visibility, With<DeathScreen>>,
    mut title: Single<(&mut TextFont, &mut TextColor), With<DeathTitle>>,
    settings: Res<Settings>,
    device: Res<ActiveGamepad>,
    mut caption: Single<&mut Text, With<DeathCaption>>,
    mut countdown: Single<&mut ui::GlyphText, With<RespawnCountdown>>,
    mut effects: ResMut<ScreenEffects>,
    mut dead_for: Local<f32>,
) {
    let dt = time.delta_secs();
    let death = player.single().ok().and_then(|life| life.death().copied());
    let mut visibility = screen.into_inner();
    let fade = match death {
        Some(death) => {
            *dead_for += dt;
            visibility.set_if_neq(Visibility::Inherited);
            let text = describe(death.cause);
            if caption.0 != text {
                caption.0 = text;
            }
            // The server's tick, as near as the client knows it: the countdown is a guide.
            let ticks = (death.respawn_tick() - timeline.tick()).max(0);
            let text = come_back(ticks, &settings, device.0);
            if countdown.0 != text {
                countdown.0 = text;
            }
            // The title comes down onto the screen, and stays.
            let settled = (*dead_for / TITLE_SETTLE).min(1.0);
            let zoom = 1.0 + (TITLE_ZOOM - 1.0) * (1.0 - settled) * (1.0 - settled);
            let (font, color) = &mut *title;
            font.font_size = FontSize::Px(TITLE_SIZE * zoom);
            color.0 = TITLE_COLOR.with_alpha(settled);
            effects.death + (1.0 - effects.death) * (1.0 - ops::exp(-DEATH_FADE_IN * dt))
        }
        None => {
            *dead_for = 0.0;
            visibility.set_if_neq(Visibility::Hidden);
            let faded = effects.death * ops::exp(-DEATH_FADE_OUT * dt);
            if faded < 1e-3 { 0.0 } else { faded }
        }
    };
    if effects.death != fade {
        effects.death = fade;
    }
}

/// What the death screen says under its title: how long the player still waits (`ticks`), then
/// which button brings it back.
fn come_back(ticks: i32, settings: &Settings, device: Option<PadStyle>) -> String {
    if ticks > 0 {
        let seconds = (ticks as f32 / TICK_RATE_HZ as f32).ceil();
        format!("Back in {seconds:.0}")
    } else {
        format!(
            "[{}] Come back",
            settings.bindings.label(Action::Jump, device)
        )
    }
}

/// Flushes the picture red, and thuds, when the local player loses health.
fn feel_wounds(
    time: Res<Time>,
    player: Query<&Health, LocalPlayer>,
    mut last: Local<Option<f32>>,
    mut effects: ResMut<ScreenEffects>,
    mut commands: Commands,
) {
    let health = player.single().ok().map(|health| health.current());
    let mut hurt = (effects.hurt - MAX_HURT * time.delta_secs() / HURT_DURATION).max(0.0);
    if let (Some(now), Some(before)) = (health, *last)
        && now < before
    {
        let wound = ((before - now) / FULL_HURT_DAMAGE).clamp(0.25, 1.0);
        hurt = hurt.max(wound * MAX_HURT);
        commands.trigger(PlaySound::new(SoundEffect::ImpactSoft).with_speed(0.6));
        // The wound that takes the last health point is a death.
        commands.trigger(if now > 0.0 {
            Rumble::Wound(wound)
        } else {
            Rumble::Death
        });
    }
    *last = health;
    if effects.hurt != hurt {
        effects.hurt = hurt;
    }
}

/// A respawn moves the local player across the map: cut to the new place rather than letting
/// the correction of its predicted position glide it there.
fn cut_to_respawn(
    player: Query<(Entity, &Life), LocalPlayer>,
    mut was_dead: Local<bool>,
    mut commands: Commands,
) {
    let Ok((entity, life)) = player.single() else {
        return;
    };
    let dead = !life.is_alive();
    if *was_dead && !dead {
        commands
            .entity(entity)
            .remove::<(PreviousVisual<Position>, PreviousVisual<Heading>)>();
    }
    *was_dead = dead;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dead_wait_then_are_told_how_to_come_back() {
        let settings = Settings::default();
        assert_eq!(
            come_back(2 * TICK_RATE_HZ as i32, &settings, None),
            "Back in 2"
        );
        // Space by default.
        let prompt = come_back(0, &settings, None);
        assert!(prompt.ends_with("] Come back"), "{prompt}");
        assert!(!prompt.contains("Unbound"), "{prompt}");
    }

    #[test]
    fn deaths_are_told_in_a_few_words() {
        assert_eq!(
            describe(DeathCause::Crushed(PropKind::SteelBlock)),
            "Flattened by a steel block"
        );
        let peer = lightyear::prelude::PeerId::Local(1);
        for item in ItemKind::ALL {
            let text = describe(DeathCause::Killed { by: peer, item });
            assert!(!text.is_empty() && text.len() < 40, "{text}");
        }
        for kind in NpcKind::ALL {
            let text = describe(DeathCause::Attacked(kind));
            assert!(!text.is_empty() && text.len() < 40, "{text}");
        }
    }
}
