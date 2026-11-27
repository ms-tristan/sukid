# Architect — gamepad

**Date:** 2026-11-28
**Branch:** `feat/gamepad`

## Decisions

| Subject | Decision | Why |
|---|---|---|
| Gamepad unplugged during a game | No automatic pause, for now | In the heat of the action, the player must be able to carry on with the keyboard at once. To revisit later. |
| Chat, player name, server address | A keyboard is needed: this limit is kept | Accepted: no on-screen keyboard. A player without a valid saved name may need the keyboard before joining. |
| Ghost presses seen while a pad changed modes | No filter | They come from one player's pad (Anbernic RG P01, in its first USB mode, 3537:1007), not from the game. A filter could swallow real presses. |
| Respawning | Players come back standing, even if crouching was toggled | Crouching belongs to the life that ended. |
| Microphone icon | Beside the small wheel with a gamepad; unchanged with a keyboard | The hotbar it sat next to is hidden with a gamepad. |
| Rumble | On wounds, death and blaster shots, 0–100 % setting, only while the gamepad is in use. Not in menus nor on the item wheel; dragging props left out | Agreed placements. |
| Window not focused | Gamepads are ignored | Unlike the keyboard and mouse, a pad would keep acting on a game behind another window. |

## Pending

- Rumble on bat and hammer hits: the server judges hits and doesn't tell the attacker. To be decided.
- PlayStation and Nintendo pads have only been simulated: to be tried with real ones. So is the
  Windows build.
