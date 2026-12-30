//! The 3D game: arena, players, creatures, props, items, third-person camera, controls and HUD,
//! and how players talk: names above heads, chat, emotes and voice.

mod aiming;
mod ammo_counter;
pub(crate) mod atmosphere;
mod beam;
mod blackout;
mod camera;
mod carried_lamps;
mod charger;
mod chat;
pub(crate) mod city;
mod coronas;
mod corpses;
mod coupling;
mod crosshair;
mod death;
mod decals;
mod doors;
mod draw_distance;
mod driving;
mod effects;
mod emotes;
mod first_person;
mod flames;
mod flashlight;
pub(crate) mod gate;
mod gears;
mod gestures;
mod giving;
mod glass;
mod grips;
pub(crate) mod hall;
mod handcar;
mod handles;
mod held_items;
mod hitmarker;
mod hotbar;
mod hud;
mod impact_sounds;
mod imported;
mod input;
mod introduction;
mod item_icons;
mod item_wheel;
mod lamp_shadows;
mod line_map;
mod marks;
mod materials;
mod melee;
mod merchant;
mod mirrors;
mod models;
mod name_tags;
mod npcs;
mod outfits;
mod paint;
mod player_list;
mod player_sounds;
mod players;
pub(crate) mod print;
mod props;
mod rain;
mod reflections;
mod render;
mod rumble;
pub mod scene;
mod spray;
mod store;
mod surprises;
mod swings;
mod switches;
mod textures;
mod title;
mod trains;
mod upgrades;
mod vehicles;
mod voice;
mod world;
mod wounds;

// What `crate::frame_report` counts.
pub(crate) use render::RetroMaterial;

use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use crate::settings_menu::SettingsMenu;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use bevy::window::WindowFocused;
use lightyear::frame_interpolation::{FrameInterpolationPlugin, FrameInterpolationSystems};
use lightyear::prelude::RollbackSystems;

/// Whether the player is playing, or in a menu (where the cursor is released and the player stands
/// still): the pause menu, typing in the chat, or choosing an emote.
#[derive(SubStates, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[source(AppState = AppState::InGame)]
pub(crate) enum GameState {
    #[default]
    Playing,
    Paused,
    Chatting,
    ChoosingEmote,
}

/// Order of the presentation systems, which turn the simulation state into what is rendered.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PresentationSystems {
    /// Write the `Transform` of players and props from their (interpolated) simulation state.
    SyncTransforms,
    /// Place the camera in the local player's head.
    Camera,
}

pub(crate) fn plugin(app: &mut App) {
    app.add_sub_state::<GameState>();
    // Smooths the predicted player between fixed ticks (rendering runs at the display rate).
    // Lightyear already adds it when the protocol registers a correction function.
    if !app.is_plugin_added::<FrameInterpolationPlugin>() {
        app.add_plugins(FrameInterpolationPlugin);
    }
    app.configure_sets(
        PostUpdate,
        (
            PresentationSystems::SyncTransforms,
            PresentationSystems::Camera,
        )
            .chain()
            .after(FrameInterpolationSystems::Interpolate)
            .after(RollbackSystems::VisualCorrection)
            .before(TransformSystems::Propagate),
    );
    // First: the others' materials need the world's light and textures.
    app.add_plugins((
        print::plugin,
        render::plugin,
        textures::plugin,
        atmosphere::plugin,
    ));
    app.add_plugins((
        city::plugin,
        world::plugin,
        players::plugin,
        props::plugin,
        (held_items::plugin, melee::plugin),
        camera::plugin,
        aiming::plugin,
        input::plugin,
        hud::plugin,
        crosshair::plugin,
        hitmarker::plugin,
        item_icons::plugin,
        item_wheel::plugin,
        hotbar::plugin,
        player_sounds::plugin,
    ))
    .add_plugins((
        ammo_counter::plugin,
        player_list::plugin,
        first_person::plugin,
    ))
    .add_plugins((
        (coronas::plugin, carried_lamps::plugin, flashlight::plugin),
        rain::plugin,
        (decals::plugin, marks::plugin),
        effects::plugin,
        flames::plugin,
        impact_sounds::plugin,
        corpses::plugin,
        draw_distance::plugin,
        death::plugin,
        rumble::plugin,
        npcs::plugin,
        wounds::plugin,
        doors::plugin,
        spray::plugin,
    ))
    .add_plugins(paint::plugin)
    .add_plugins((
        (glass::plugin, mirrors::plugin, reflections::plugin),
        swings::plugin,
        vehicles::plugin,
        (
            trains::plugin,
            handcar::plugin,
            upgrades::plugin,
            store::plugin,
            gate::plugin,
            merchant::plugin,
            coupling::plugin,
            gears::plugin,
            charger::plugin,
        ),
        driving::plugin,
        switches::plugin,
        surprises::plugin,
        line_map::plugin,
        introduction::plugin,
        blackout::plugin,
        hall::plugin,
    ))
    .add_plugins((
        name_tags::plugin,
        chat::plugin,
        emotes::plugin,
        gestures::plugin,
        giving::plugin,
        grips::plugin,
        voice::plugin,
        title::plugin,
    ));
    app.add_systems(
        Update,
        (
            // Over the pause menu, Escape closes the settings instead.
            toggle_pause.run_if(in_state(SettingsMenu::Closed)),
            pause_when_unfocused,
        )
            .run_if(in_state(AppState::InGame)),
    );
}

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut commands: Commands,
) {
    if keys.just_pressed(KeyCode::Escape) {
        match state.get() {
            GameState::Playing => next_state.set(GameState::Paused),
            GameState::Paused | GameState::Chatting | GameState::ChoosingEmote => {
                next_state.set(GameState::Playing);
                commands.trigger(PlaySound::new(SoundEffect::Back));
            }
        }
    }
}

/// Release the cursor and stop moving when the window loses focus.
fn pause_when_unfocused(
    mut focus_events: MessageReader<WindowFocused>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if focus_events.read().any(|event| !event.focused) {
        next_state.set(GameState::Paused);
    }
}
