# Recorded sources

Recordings from [Freesound](https://freesound.org), the
[Internet Archive](https://archive.org) and [Wikimedia Commons](https://commons.wikimedia.org),
each released under [Creative Commons 0](https://creativecommons.org/publicdomain/zero/1.0/) (public domain: no
attribution required, credited here all the same). `tools/generate_sounds.py` reads these clips and
gives them the game's grain (22 kHz, reverb, PS-ADPCM): every sound of the game is made of them.

Each clip was cut once from the sound's HQ preview (from the Internet Archive's FLAC or Commons'
Ogg file for those), at the start and for the length given, to 22,050 Hz mono 16-bit:

```sh
ffmpeg -ss <start> -t <length> -i <recording> -ac 1 -ar 22050 -c:a pcm_s16le -map_metadata -1 -fflags +bitexact <clip>.wav
```

Add a recording only if its page says Creative Commons 0, and list it here. Anyone can upload to the
Internet Archive under any licence: take only what its author recorded. Nicholas A. Judy's files name
the microphone he used; those that don't aren't clearly his.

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
| `ui_click.wav` | [Soft UI Button Click](https://freesound.org/people/Jummit/sounds/528561/) | Jummit | 0 s, 0.15 s |
| `ui_wood.wav` | [User Interface Elegant Wooden Confirmation Sound](https://freesound.org/people/qubodup/sounds/822568/) | qubodup | 0 s, 0.25 s |
| `ui_switch.wav` | [Flicking a Switch](https://freesound.org/people/njjjjjjjjjjjjjjjjjjjjjjjj/sounds/566176/) | njjjjjjjjjjjjjjjjjjjjjjjj | 0 s, 0.09 s |
| `typewriter_bell.wav` | [Typewriter Bell.wav](https://freesound.org/people/ramsamba/sounds/318687/) | ramsamba | 0 s, 0.7 s |
| `ledge_climb.wav` | [Recording of a Ledge Climb (climbing to a concrete roof from a wall jump)](https://freesound.org/people/modusmogulus/sounds/812599/) | modusmogulus | 0.25 s, 0.9 s |
| `jump_down_gravel.wav` | [Human jumping down to gravel w/ impact](https://freesound.org/people/DeqstersLab/sounds/819656/) | DeqstersLab | 0.3 s, 0.6 s |
| `gravel_slide.wav` | [Boots Gravel Feet Slide  1_5](https://freesound.org/people/Joao_Janz/sounds/504383/) | Joao_Janz | 0 s, 1 s |
| `keys.wav` | [Picking Up Keys](https://freesound.org/people/WeeJee_vdH/sounds/267711/) | WeeJee_vdH | 1 s, 0.5 s |
| `throw.wav` | [Throwing / Whip Effect](https://freesound.org/people/denao270/sounds/346373/) | denao270 | 0.05 s, 0.25 s |
| `unholster.wav` | [Pistol Draw Unholster](https://freesound.org/people/nioczkus/sounds/377145/) | nioczkus | 0.15 s, 0.5 s |
| `stick_swing.wav` | [Woosh (stick swung in the air)](https://freesound.org/people/Dalesome/sounds/352719/) | Dalesome | 0 s, 0.4 s |
| `pistol_reload.wav` | [1911 Reload](https://freesound.org/people/nioczkus/sounds/396331/) | nioczkus | 0 s, 1 s |
| `dry_fire.wav` | [9mm Handgun Being Dry Fired](https://freesound.org/people/ser%C3%B8ut%C5%8Dnin--depriv%C9%99d/sounds/674568/) | serøutōnin--deprivəd | 0 s, 0.25 s |
| `shells.wav` | [bullet shells - handfull - consolidated.wav](https://freesound.org/people/Anthousai/sounds/337236/) | Anthousai | 16 s, 0.5 s |
| `bandage.wav` | [Tape Bandages Rip](https://freesound.org/people/SecureSubset/sounds/800275/) | SecureSubset | 0 s, 0.81 s |
| `box_fall.wav` | [Box Falling Down](https://freesound.org/people/danlucaz/sounds/500283/) | danlucaz | 0 s, 0.5 s |
| `dove_coo.wav` | [Domestic Dove Coo](https://freesound.org/people/haulaway/sounds/735366/) | haulaway | 1.55 s, 0.95 s |
| `wing_flaps.wav` | [short pigeon wing flap](https://freesound.org/people/zouzmusic/sounds/414671/) | zouzmusic | 0 s, 1.35 s |
| `cat_meow.wav` | [cat meow short](https://freesound.org/people/skymary/sounds/412017/) | skymary | 0.25 s, 1.4 s |
| `cat_hiss.wav` | [catHisses1.wav](https://freesound.org/people/Zabuhailo/sounds/146963/) | Zabuhailo | 0.15 s, 1.3 s |
| `cat_purr.wav` | [Cat purring](https://freesound.org/people/cubilon/sounds/130968/) | cubilon | 10 s, 1.6 s |
| `pat.wav` | [Pat on the shoulder.wav](https://freesound.org/people/theshuggie/sounds/371035/) | theshuggie | 0.28 s, 0.3 s |
| `doorknob_rattle.wav` | [Locked doorknob rattle 3.wav](https://freesound.org/people/CastIronCarousel/sounds/216875/) | CastIronCarousel | 0.38 s, 0.5 s |
| `city_night.wav` | [Downtown LA, Little Tokyo, late night semi distant traffic.wav](https://freesound.org/people/janbezouska/sounds/330427/) | janbezouska | 30 s, 20.5 s |
| `transformer.wav` | [Power Transformer Waterloo Station London-2.aiff](https://freesound.org/people/kiefspoon/sounds/144559/) | kiefspoon | 20 s, 4.5 s |
| `boiler_room.wav` | [boiler room](https://freesound.org/people/rucisko/sounds/164746/) | rucisko | 4 s, 8.5 s |
| `cave_drips.wav` | [Water Dripping in Cave.wav](https://freesound.org/people/Sclolex/sounds/177958/) | Sclolex | 0.5 s, 12.5 s |
| `underground_wind.wav` | [AMBUndr_Subterranean Howling Wind Loop_KOLBYR_FREE SOUNDS](https://freesound.org/people/KolbyRFX/sounds/852822/) | KolbyRFX | 20 s, 12.5 s |
| `radio_noise.wav` | [Radio Noise.wav](https://freesound.org/people/RutgerMuller/sounds/50750/) | RutgerMuller | 2 s, 10.5 s |
| `fire.wav` | [Fire Crackle and Flames 002](https://freesound.org/people/TheWoodlandNomad/sounds/363092/) | TheWoodlandNomad | 2 s, 6.5 s |
| `river.wav` | [Rushing River Loop](https://freesound.org/people/ThanksForTheInspiration/sounds/523022/) | ThanksForTheInspiration | 0.5 s, 10.5 s |
| `rain.wav` | [1 Minute Rain (Medium)](https://freesound.org/people/yzhamua/sounds/188655/) | yzhamua | 10 s, 12.5 s |
| `spray.wav` | [Spray Paint.wav](https://freesound.org/people/sKydran/sounds/240899/) | sKydran | 0.04 s, 0.52 s |
| `spray_rattle.wav` | [Spray Can Rattle 170428_1483.wav](https://freesound.org/people/megashroom/sounds/390334/) | megashroom | 0.28 s, 0.6 s |
| `morse_sos.wav` | [Autoalarm SOS.ogg](https://commons.wikimedia.org/wiki/File:Autoalarm_SOS.ogg) | Cqdx | 14.35 s, 7.3 s |
| `car_horn.wav` | [VEHHorn-Samsung Galaxy Smartphone, CU_Toyota Highlander, Honking, Various, Outdoors_Nicholas Judy_TDC.flac](https://archive.org/details/Designers-Choice-Collection-Vehicles) | Nicholas A. Judy | 8.72 s, 0.6 s |
| `truck_latch.wav` | [VEHMech-Samsung Galaxy Smartphone, CU_Semitruck, Trailer, Unlatch, Open, Close, Latch_Nicholas Judy_TDC.flac](https://archive.org/details/Designers-Choice-Collection-Vehicles) | Nicholas A. Judy | 13.49 s, 0.57 s |
| `percolator.wav` | [MACHAppl-Samsung Galaxy Smartphone, MCU_Coffee Percolator, Working, Looped_Nicholas Judy_TDC.flac](https://archive.org/details/Designers-Choice-Collection-Machines) | Nicholas A. Judy | 18.6 s, 5.5 s |
| `wooden_clicks.wav` | [MUSCPerc-Blue Snowball Microphone, CU_Thai Wooden Frog, Grinds, Ribbits_Nicholas Judy_TDC.flac](https://archive.org/details/Designers-Choice-Collection-Musical) | Nicholas A. Judy | 25.33 s, 0.65 s |
| `crow_caw.wav` | [BIRDCrow-Samsung Galaxy Smartphone, CU_Angry Crows, Cawing, Fighting_The Designer's Choice_GNRL1.flac](https://archive.org/details/Designers-Choice-Collection-Birds) | Nicholas A. Judy | 122.43 s, 0.5 s |
| `blue_jay.wav` | [BIRDCrow-Samsung Galaxy Smartphone, CU_Blue Jay Cry, Single, High Pitch_The Designer's Choice_GNRL1.flac](https://archive.org/details/Designers-Choice-Collection-Birds) | Nicholas A. Judy | 0 s, 0.6 s |
| `harpy_cry.wav` | [CREAAvian-Blue Snowball Microphone, CU_Harpy, Cries_The Designer's Choice_GNRL1.flac](https://archive.org/details/Designers-Choice-Collection-Creatures) | Nicholas A. Judy | 5.62 s, 2.3 s |
| `chains.wav` | [CHAINMvmt-Blue Snowball Microphone, CU_Chains, Rustling, On Wood_The Designer's Choice_GNRL2.flac](https://archive.org/details/Designers-Choice-Collection-Chains) | Nicholas A. Judy | 42.4 s, 3.4 s |
| `winch_ratchet.wav` | [MECHRtch-Blue Snowball Microphone_Winch, Wind Up, Squeaky, Mechanical_Nicholas Judy_TDC.flac](https://archive.org/details/Designers-Choice-Collection-Mechanical) | Nicholas A. Judy | 37.86 s, 0.5 s |
| `brick.wav` | [CERMImpt-Samsung Galaxy Smartphone, CU_Brick, Drop_Nicholas Judy_TDC.flac](https://archive.org/details/Designers-Choice-Collection-Ceramics) | Nicholas A. Judy | 3.58 s, 0.5 s |
| `stones.wav` | [ROCKCrsh-Samsung Galaxy Smartphone, CU_Small Stones, Kicked, X4_Nicholas Judy_TDC.flac](https://archive.org/details/Designers-Choice-Collection-Rocks) | Nicholas A. Judy | 7.2 s, 0.95 s |
| `train_horn.wav` | [renfe 310 horn](https://freesound.org/people/Fercraft64/sounds/684652/) | Fercraft64 | 0.04 s, 2.05 s |
| `train_air.wav` | [Train air release between cars - hit.wav](https://freesound.org/people/Singular_Estudio/sounds/136462/) | Singular_Estudio | 0.1 s, 1.6 s |
| `door_unlatch.wav` | [Door_Unlatch_1](https://freesound.org/people/SignatureSoundsOrg/sounds/872999/) | SignatureSoundsOrg | 0.08 s, 0.36 s |
| `harmonium_low.wav` | [Harmonium Samples - All Keys and Drones](https://freesound.org/people/donyaquick/sounds/330410/) | donyaquick | 89.9 s, 2 s |
| `harmonium_high.wav` | [Harmonium Samples - All Keys and Drones](https://freesound.org/people/donyaquick/sounds/330410/) | donyaquick | 201.5 s, 6 s |
| `counter_bell.wav` | [reception bell1.mp3](https://freesound.org/people/kleinhirn2000/sounds/96521/) | kleinhirn2000 | 0.05 s, 1.7 s |
| `telephone_bell.wav` | [Ringtone: 1960s office phone](https://freesound.org/people/knufds/sounds/345805/) | knufds | 0.4 s, 2.9 s |
| `busy_line.wav` | [busy signal.wav](https://freesound.org/people/Osiruswaltz/sounds/432418/) | Osiruswaltz | 0.85 s, 4.5 s |
| `shutter_roll.wav` | [Electric shutters opening - close up](https://freesound.org/people/khenshom/sounds/557377/) | khenshom | 1 s, 2.6 s |
| `gibberish.wav` | [cartoon gibberish](https://freesound.org/people/riippumattog/sounds/869776/) | riippumattog | 0.2 s, 3.4 s |
| `office_stamp.wav` | [traditional stamp.wav](https://freesound.org/people/I.fekry/sounds/470710/) | I.fekry | 0.45 s, 0.6 s |
| `handset.wav` | [Phone pick up / hang up](https://freesound.org/people/deraj/sounds/218083/) | deraj | 3.2 s, 0.7 s |
| `bulb_horn.wav` | [Honk! (Vintage Bicycle Horn)](https://freesound.org/people/Breviceps/sounds/468441/) | Breviceps | 0.03 s, 1.1 s |
| `tram_bell.wav` | [Bell.](https://freesound.org/people/SamsterBirdies/sounds/486088/) | SamsterBirdies | 0.04 s, 2.4 s |
| `contactor.wav` | [Contactor/motor overload relay noises](https://freesound.org/people/tt_runscript/sounds/807384/) | tt_runscript | 77.36 s, 0.7 s |
| `power_switch.wav` | [Switch.Big.Power.wav](https://freesound.org/people/jessepash/sounds/139970/) | jessepash | 1.3 s, 0.7 s |
| `camera_flash.wav` | [camera with flash.wav](https://freesound.org/people/skynproduction/sounds/91480/) | skynproduction | 0.6 s, 2.4 s |
| `music_box.wav` | [Music box note](https://freesound.org/people/thomasjaunism/sounds/218459/) | thomasjaunism | 0 s, 1.6 s |
| `trolley_rattle.wav` | [shopping cart metal rattle push ext.flac](https://freesound.org/people/kyles/sounds/453553/) | kyles | 10 s, 8.5 s |
| `siren.wav` | [Broadmoor Hospital Siren Test.mp3](https://freesound.org/people/hyderpotter/sounds/80460/) | hyderpotter | 140 s, 5.2 s |
| `torch_switch.wav` | [Flashlight Switch Click](https://freesound.org/people/Ralph0o7/sounds/690300/) | Ralph0o7 | 0 s, 0.18 s |
| `santa_laugh.wav` | [santa - ho ho ho #1.wav](https://freesound.org/people/canucklovingbrit/sounds/110641/) | canucklovingbrit | 0 s, 2.1 s |
| `lake_ice.wav` | [ski_04.wav](https://freesound.org/people/blaukreuz/sounds/52151/) | blaukreuz | 0 s, 0.9 s |
| `sleigh_bells.wav` | [Jingle-Bell.wav](https://freesound.org/people/romulofs/sounds/127553/) | romulofs | 0.9 s, 1.6 s |
| `steam_whistle.wav` | [pheep.wav](https://freesound.org/people/wintermike/sounds/698578/) | wintermike | 0.36 s, 0.95 s |
| `jacobs_ladder.wav` | [Jacob's ladder (electricity)](https://freesound.org/people/bethanyjodenton/sounds/466477/) | bethanyjodenton | 9.36 s, 4.4 s |
