//! Dying, as the local player sees it: the world fades to sepia under a big title saying what
//! happened, how long the player waits, then which button brings it back; getting hurt flushes
//! the picture red. Downed, the world fades slowly, with the time left to revive the player.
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
use lightyear::prelude::{LocalTimeline, Tick};
use sukid_shared::battery::{Giving, Power, Stranded, is_too_flat};
use sukid_shared::config::TICK_RATE_HZ;
use sukid_shared::items::ItemKind;
use sukid_shared::life::{BLEED_OUT, DeathCause, Down, Life};
use sukid_shared::names::PlayerName;
use sukid_shared::npc::NpcKind;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Heading, Health, PlayerId, Position};

/// How fast the world fades out when the player dies, and back when it comes back, per second.
const DEATH_FADE_IN: f32 = 1.6;
const DEATH_FADE_OUT: f32 = 4.0;
/// How far the world is faded for a downed player, as it falls and as its time runs out, out of 1.
const DOWN_FADE: (f32, f32) = (0.25, 0.8);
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
            None => "Beaten down with bare hands".into(),
            Some(ItemKind::Bat) => "Beaten down with a bat".into(),
            Some(ItemKind::Hammer) => "Hammered flat".into(),
            Some(ItemKind::Pistol) => "Shot down".into(),
            Some(ItemKind::Rifle) => "Gunned down".into(),
            Some(ItemKind::Spray(_)) => "Beaten down with a can".into(),
            Some(ItemKind::Throat) => "Beaten down with a throat".into(),
            Some(ItemKind::Part) => "Beaten down with a robot's part".into(),
            Some(ItemKind::Camera) => "Beaten down with a camera".into(),
            Some(ItemKind::Flashlight) => "Beaten down with a flashlight".into(),
        },
        DeathCause::Exploded => "Blown to pieces".into(),
        DeathCause::Drowned => "Swept away by the river".into(),
        DeathCause::Smashed => "Smashed at full speed".into(),
        DeathCause::Drained => "Out of battery".into(),
        DeathCause::Attacked(NpcKind::Zombie) => "Mauled by a zombie".into(),
        DeathCause::Attacked(NpcKind::Porter) => "Run down by a porter".into(),
        DeathCause::Attacked(NpcKind::Crawler) => "Dragged down by the ankles".into(),
        DeathCause::Attacked(NpcKind::Listener) => "The Listener heard you".into(),
        DeathCause::Attacked(NpcKind::Frost) => "Grandfather Frost gave you your present".into(),
        DeathCause::Attacked(kind) => {
            format!("Attacked by a {}", kind.definition().label.to_lowercase())
        }
    }
}

/// What the screen of a downed player with `power` left says under its title, `by` being who helps it:
/// what happened, how long it lasts and which button (`jump`) gives up, or who is there and how far it is.
fn hang_on(
    down: &Down,
    power: Option<Power>,
    by: Option<&PlayerName>,
    now: Tick,
    jump: &str,
) -> (String, String) {
    let lacking = power.filter(|power| is_too_flat(down, *power));
    match (down.revival, lacking, by) {
        (Some(revival), _, Some(name)) => (
            format!("{name} is getting you back on your feet"),
            format!("{:.0}%", 100.0 * revival.progress(now)),
        ),
        (_, Some(power), Some(name)) => (
            format!("{name} is giving you battery"),
            format!("{:.0}%", 100.0 * power.0),
        ),
        _ => {
            let seconds = (down.ticks_left(now) as f32 / TICK_RATE_HZ as f32).ceil();
            let what = match lacking {
                Some(_) => "Out of battery: a teammate must give you some".into(),
                None => describe(down.cause),
            };
            (
                what,
                format!("Call for help! {seconds:.0} s left, or hold [{jump}] to give up"),
            )
        }
    }
}

/// Shows the death screen while the local player is dead or downed, and fades the world accordingly.
fn show_death(
    time: Res<Time>,
    timeline: Res<LocalTimeline>,
    player: Query<(&PlayerId, &Life, Option<&Power>, Has<Stranded>), LocalPlayer>,
    players: Query<(&PlayerId, &PlayerName, &Giving, Has<Stranded>)>,
    screen: Single<&mut Visibility, With<DeathScreen>>,
    mut title: Single<
        (&mut Text, &mut TextFont, &mut TextColor),
        (With<DeathTitle>, Without<DeathCaption>),
    >,
    settings: Res<Settings>,
    device: Res<ActiveGamepad>,
    mut caption: Single<&mut Text, With<DeathCaption>>,
    mut countdown: Single<&mut ui::GlyphText, With<RespawnCountdown>>,
    mut effects: ResMut<ScreenEffects>,
    mut shown: Local<(&'static str, f32)>,
) {
    let dt = time.delta_secs();
    // The server's tick, as near as the client knows it: the countdowns are a guide.
    let now = timeline.tick();
    // The title, what is under it, and how far the world fades.
    let screens = match player.single() {
        Ok((me, Life::Downed(down), power, _)) => {
            let helps = |(id, _, giving, _): &(&PlayerId, _, &Giving, _)| {
                giving.0 == Some(me.0) || down.revival.is_some_and(|revival| revival.by == id.0)
            };
            let by = players.iter().find(helps).map(|(_, name, ..)| name);
            let jump = settings.bindings.label(Action::Jump, device.0);
            let (what, left) = hang_on(down, power.copied(), by, now, &jump);
            let (first, last) = DOWN_FADE;
            let gone = 1.0 - down.ticks_left(now) as f32 / BLEED_OUT as f32;
            Some(("DOWN", what, left, first + (last - first) * gone))
        }
        Ok((_, Life::Dead(_), _, true)) if players.iter().all(|(.., stranded)| stranded) => {
            let what = "Nobody is left, and the charger is out of power".into();
            let next = "You start over, on a new journey".into();
            Some(("GAME OVER", what, next, 1.0))
        }
        Ok((_, Life::Dead(death), _, true)) => {
            let left = "The charger is out of power: it needs a battery to bring you back".into();
            Some(("LIGHTS OUT", describe(death.cause), left, 1.0))
        }
        Ok((_, Life::Dead(death), _, false)) => {
            let ticks = (death.respawn_tick() - now).max(0);
            let left = come_back(ticks, &settings, device.0);
            Some(("LIGHTS OUT", describe(death.cause), left, 1.0))
        }
        _ => None,
    };
    let mut visibility = screen.into_inner();
    let fade = match screens {
        Some((name, what, left, faded)) => {
            let (text, font, color) = &mut *title;
            if shown.0 != name {
                *shown = (name, 0.0);
                text.0 = name.into();
            }
            shown.1 += dt;
            visibility.set_if_neq(Visibility::Inherited);
            if caption.0 != what {
                caption.0 = what;
            }
            if countdown.0 != left {
                countdown.0 = left;
            }
            // The title comes down onto the screen, and stays.
            let settled = (shown.1 / TITLE_SETTLE).min(1.0);
            let zoom = 1.0 + (TITLE_ZOOM - 1.0) * (1.0 - settled) * (1.0 - settled);
            font.font_size = FontSize::Px(TITLE_SIZE * zoom);
            color.0 = TITLE_COLOR.with_alpha(settled);
            effects.death + (faded - effects.death) * (1.0 - ops::exp(-DEATH_FADE_IN * dt))
        }
        None => {
            *shown = default();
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
    fn the_downed_know_how_long_they_last_and_who_helps() {
        use sukid_shared::life::{REVIVE_TIME, Revival};
        let ada = PlayerName::new("Ada").unwrap();
        let down = Down {
            cause: DeathCause::Fall,
            until: Tick(BLEED_OUT),
            corpse: 0,
            revival: None,
        };
        let now = Tick(10 * TICK_RATE_HZ as u32);
        let (what, left) = hang_on(&down, None, None, now, "Space");
        assert_eq!(what, describe(DeathCause::Fall));
        assert_eq!(left, "Call for help! 50 s left, or hold [Space] to give up");
        let revival = Revival {
            by: lightyear::prelude::PeerId::Local(1),
            since: now - REVIVE_TIME / 2,
        };
        let down = Down {
            revival: Some(revival),
            ..down
        };
        let (what, left) = hang_on(&down, None, Some(&ada), now, "Space");
        assert!(what.starts_with("Ada "), "{what}");
        assert_eq!(left, "50%");
        // Out of battery, a teammate has to give it some first.
        let down = Down {
            cause: DeathCause::Drained,
            revival: None,
            ..down
        };
        let (what, _) = hang_on(&down, Some(Power(0.0)), None, now, "Space");
        assert!(what.contains("a teammate must give"), "{what}");
        let (what, left) = hang_on(&down, Some(Power(0.1)), Some(&ada), now, "Space");
        assert_eq!((&*what, &*left), ("Ada is giving you battery", "10%"));
    }

    #[test]
    fn deaths_are_told_in_a_few_words() {
        assert_eq!(
            describe(DeathCause::Crushed(PropKind::SteelBlock)),
            "Flattened by a steel block"
        );
        let peer = lightyear::prelude::PeerId::Local(1);
        for item in ItemKind::ALL.map(Some).into_iter().chain([None]) {
            let text = describe(DeathCause::Killed { by: peer, item });
            assert!(!text.is_empty() && text.len() < 40, "{text}");
        }
        for kind in NpcKind::ALL {
            let text = describe(DeathCause::Attacked(kind));
            assert!(!text.is_empty() && text.len() < 40, "{text}");
        }
    }
}
