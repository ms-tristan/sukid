# Backlog

Ideas kept for later, from the server load and denial-of-service tests of November 2026 (branch
`fix/server-dos`). Nothing here is committed to. Figures come from bots on one laptop (i7-1355U,
turbo on), over localhost: compare them with each other rather than trusting them as capacity.

## Suggested order

1. Open the pull request for `fix/server-dos`, and let CI run what couldn't run locally
   (`cargo-deny`).
2. Play with real people on other machines: how it feels, voice, a real network.
3. Bring back the useful warnings.
4. Relay fewer voices.

## Bring back the useful warnings

The server's log filter (`main.rs`) silences `lightyear_netcode::error` below `error`, and all of
`lightyear_udp::endpoint`, because any stranger could flood the log through them. That also hides
what an operator may want to know: a full server, a refused or reused token, a clock that went
backwards (netcode), and socket receive or send errors (UDP).

Idea: report some of them ourselves, rate-limited. Netcode's server plugin also writes a
`NetcodeServerError` message for each error: check that our code can read it. The UDP socket errors
have no such message as far as we looked.

## Relay fewer voices

Each voice packet goes to every player within earshot, so the cost grows with the square of a
crowd. Total upload measured, IP and UDP headers included, with every bot talking nonstop (an
extreme case):

| Players | Silent | Gathered and talking |
|---|---|---|
| 32 | 6.5 Mbit/s | 39 Mbit/s |
| 64 | 25 Mbit/s | 155 Mbit/s |
| 96 | not measured | 341 Mbit/s |

At 96 gathered and talking, frames were also over the 15.6 ms budget (p99 39 ms).

Idea: send each listener only the 4 to 6 closest voices. The gain is not measured. It changes the
game (some voices go unheard), and who is closest can flicker in a crowd. Worth it for 32 players
or more with voice, mostly on a home connection.

## Not planned

- Attacks from many addresses (8 are enough to hold every token handshake) and heavy UDP floods
  (frames over budget from about 10 000 junk datagrams per second, while they last): a public
  server needs protection in front of it (host, firewall, anti-DDoS).
- 96 players: the default limit is 32.

## Not tested yet

Real players, a second machine, the internet, how latency feels (smoothness, position
corrections), sessions longer than 15 minutes.
