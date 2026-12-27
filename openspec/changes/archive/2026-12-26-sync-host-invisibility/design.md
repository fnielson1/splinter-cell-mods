# Design

The game sends six values with every frame and runs a frame only once it has both players'. One is its own sync check,
one is used while loading, and four are for checksums it never takes. SplinterAPI sends the box in the second of these,
so it arrives in step with the frame, without traffic or timing of our own.

- The host is the player with the lowest station number. The host creates the session, so it is number 1.
- The value carries a mark. Unless both players send it, the setting is off, so one updated PC cannot cause a drift.
- A frame sent twice keeps the value first sent.
- Off until frame 16: the game starts a mission over after a few frames, and in those one copy may not list the other.
- Cheats times its looks for players and devices by the game's frame number, the same on both copies.

Rejected: a channel of our own over the network hooks, which would still have to agree on a frame; and asking both
players to tick the box, which one forgetting breaks.
