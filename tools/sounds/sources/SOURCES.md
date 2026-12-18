# Recorded sources

Recordings from [Freesound](https://freesound.org), each released under
[Creative Commons 0](https://creativecommons.org/publicdomain/zero/1.0/) (public domain: no
attribution required, credited here all the same). `tools/generate_sounds.py` reads these clips and
gives them the game's grain (22 kHz, reverb, PS-ADPCM), as it does the sounds it synthesizes.

Each clip was cut once from the sound's HQ preview, at the start and for the length given, to
22,050 Hz mono 16-bit:

```sh
ffmpeg -ss <start> -t <length> -i <preview.mp3> -ac 1 -ar 22050 -c:a pcm_s16le -map_metadata -1 -fflags +bitexact <clip>.wav
```

Add a recording only if its page says Creative Commons 0, and list it here.

| Clip | Recording | Author | Cut |
|---|---|---|---|
| `train_rolling.wav` | [Moscow subway train ride - interior ambience - Kaluzhsko-Rizhskaya subway line XY mics.flac](https://freesound.org/people/gladkiy/sounds/333943/) | gladkiy | 17.5 s, 8.5 s |
| `rail_clack.wav` | [Russia trans-siberian train wheels railroad .WAV](https://freesound.org/people/Martin.Sadoux/sounds/415769/) | Martin.Sadoux | 14.10 s, 0.55 s |
| `train_doors.wav` | [Paris Metro doors closing](https://freesound.org/people/wlabarron/sounds/510932/) | wlabarron | 3.26 s, 3.44 s |
| `train_brakes.wav` | [metro subway Montreal arrive and stop brake squeal](https://freesound.org/people/kyles/sounds/450888/) | kyles | 3.4 s, 4.4 s |
| `train_motor.wav` | [tram1 accelerate from stop](https://freesound.org/people/minhvu17/sounds/839798/) | minhvu17 | 8.3 s, 2.6 s |
| `tunnel_room.wav` | [Room Tone, Sci Fi, Large Hall](https://freesound.org/people/Kinoton/sounds/353159/) | Kinoton | 0.5 s, 20 s |
| `metal_slam.wav` | [door metal big heavy close kinda slam thud echo offmic.wav](https://freesound.org/people/kyles/sounds/406197/) | kyles | 0 s, 2.96 s |
| `footstep_concrete.wav` | [Footsteps - Stone, Rock, Concrete, Cement](https://freesound.org/people/SecureSubset/sounds/813622/) | SecureSubset | 2.17 s, 0.35 s |
| `footstep_snow.wav` | [footsteps in fresh snow](https://freesound.org/people/florianreichelt/sounds/453168/) | florianreichelt | 12.66 s, 0.40 s |
| `footstep_metal.wav` | [Metal Steps](https://freesound.org/people/Phil25/sounds/208101/) | Phil25 | 14.89 s, 0.35 s |
| `footstep_gravel.wav` | [single footsteps walking across gravel.WAV](https://freesound.org/people/Anya_Media/sounds/647693/) | Anya_Media | 7.17 s, 0.40 s |
| `pistol.wav` | [9mm pistol shot](https://freesound.org/people/michorvath/sounds/427592/) | michorvath | 0 s, 1.66 s |
| `rifle.wav` | [An automatic rifle being shot once // punchy sounding](https://freesound.org/people/ser%C3%B8ut%C5%8Dnin--depriv%C9%99d/sounds/855654/) | serøutōnin--deprivəd | 0 s, 0.78 s |
| `explosion.wav` | [Explosion](https://freesound.org/people/qubodup/sounds/442958/) | qubodup | 0 s, 0.83 s |
| `glass.wav` | [Glass Shatter 1.wav](https://freesound.org/people/Greg_Surr/sounds/554565/) | Greg_Surr | 0 s, 2.27 s |
| `zombie_groan.wav` | [Zombie Growl 01](https://freesound.org/people/Ezcah/sounds/204821/) | Ezcah | 0 s, 2.72 s |
| `zombie_gargle.wav` | [Zombie gargles](https://freesound.org/people/Breviceps/sounds/445983/) | Breviceps | 0 s, 0.87 s |
| `metal_clang.wav` | [Basic Metal Clang Free](https://freesound.org/people/AardsReal/sounds/842171/) | AardsReal | 0 s, 0.69 s |
| `wood_thud.wav` | [Wooden Thud (Mono)](https://freesound.org/people/Breviceps/sounds/449955/) | Breviceps | 0 s, 0.5 s |
| `punch.wav` | [Face Punch, Body Impact, 4x](https://freesound.org/people/Kinoton/sounds/503277/) | Kinoton | 5.09 s, 0.6 s |
| `door_creak.wav` | [Wooden door creaking](https://freesound.org/people/TheBuilder15/sounds/367052/) | TheBuilder15 | 0 s, 3.38 s |
| `stone_drag.wav` | [stone_sliding.wav](https://freesound.org/people/Rooms_Boxes/sounds/424169/) | Rooms_Boxes | 42.0 s, 2.5 s |
