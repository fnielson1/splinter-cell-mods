# network-interception Specification

## Purpose
Lets a mod see who the game talks to and redirect that traffic, as joining a host by a typed address requires.

## Requirements

### Requirement: Mods can observe traffic
The API SHALL report to subscribed mods the IPv4 address and port of each destination the game sends or connects to and
of each sender it receives from, including replies that complete later.

#### Scenario: Outgoing packet
- **WHEN** the game sends to an address
- **THEN** subscribed mods are told that address and port

#### Scenario: Delayed reply
- **WHEN** a receive finishes after the game's call returned
- **THEN** subscribed mods are told the sender

### Requirement: Mods can redirect outgoing packets
A mod SHALL be able to replace the destination of a packet the game sends, or have an extra copy sent elsewhere.

#### Scenario: Extra copy of a broadcast
- **WHEN** a mod asks for a copy of a broadcast to go to another address
- **THEN** both the broadcast and the copy are sent, and the game sees the result of its own send

### Requirement: Mods can change the reported sender
A mod SHALL be able to change the sender address the game is given for a received packet.

#### Scenario: Reply from a typed address
- **WHEN** a mod replaces the sender of a reply
- **THEN** the game sees the replacement

### Requirement: Untouched traffic is unaffected
Traffic no mod changes SHALL behave exactly as without the API, including results and error codes.

#### Scenario: Observer only
- **WHEN** mods only observe
- **THEN** the game's sends and receives return what they would have without the API
