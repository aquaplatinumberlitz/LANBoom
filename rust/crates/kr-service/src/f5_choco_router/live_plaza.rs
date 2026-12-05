use super::{C4Delivery, C4Error, C4Result};
use crate::accounts::{Player, Store};
use crate::choco_chat::{CHAT_PLAYER_CAP, F5PlazaZone, F5SocialPolicy, authorize_plaza_chat};
use kr_wire::kr00967 as w;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct PlazaConfig {
    pub endpoint: w::PlazaEndpoint,
    pub map: w::PlazaMap,
}

/// Trusted projection from the player's profile, equipped inventory and
/// negotiated capabilities; none of these fields are taken from 689/647.
#[derive(Clone, Debug)]
pub struct PlazaProjection {
    pub profile: w::PlazaBlob,
    pub character: u8,
    pub character_variant: u8,
    pub x: u16,
    pub y: u16,
    pub lookup_key: u64,
    pub local_key: u32,
    pub accessories: w::SlotAccessoryPacket,
    pub pet: Option<w::PetInfo>,
    pub pet_gate: bool,
    pub pet_extra_gate: bool,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    Connecting,
    Staged,
    Loading,
    Active,
}

struct Occupant {
    name: String,
    phase: Phase,
    zone_map: String,
    actor: w::PlazaActor,
    local_key: u32,
    last_position: Option<w::PlazaMove>,
    pet: Option<w::PetInfo>,
    pet_gate: bool,
    pet_extra_gate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PortalTarget {
    zone_map: &'static str,
    spawn_x: u16,
    spawn_y: u16,
}

/// Exact `<LobbySquareScript>` portal triggers (`1 tile = 40x40 px`) for walk (`653`/`654`).
/// Destination spawns are placed clear of the return trigger so movement ticks never bounce.
fn detect_portal_walk(zone_map: &str, x_px: u16, y_px: u16) -> Option<PortalTarget> {
    let tx = x_px / 40;
    let ty = y_px / 40;
    match zone_map {
        "LobbySquare01" => {
            if (22..=24).contains(&tx) && (18..=19).contains(&ty) {
                Some(PortalTarget {
                    zone_map: "LobbyCaffe01",
                    spawn_x: 980,
                    spawn_y: 1260,
                })
            } else if tx >= 44 && (14..=21).contains(&ty) {
                Some(PortalTarget {
                    zone_map: "LobbySquare02",
                    spawn_x: 140,
                    spawn_y: 720,
                })
            } else {
                None
            }
        }
        "LobbyCaffe01" => (ty >= 34).then_some(PortalTarget {
            zone_map: "LobbySquare01",
            spawn_x: 940,
            spawn_y: 840,
        }),
        "LobbySquare02" => {
            if tx <= 1 && (14..=21).contains(&ty) {
                Some(PortalTarget {
                    zone_map: "LobbySquare01",
                    spawn_x: 1700,
                    spawn_y: 700,
                })
            } else if (10..=12).contains(&tx) && (16..=17).contains(&ty) {
                Some(PortalTarget {
                    zone_map: "LobbyPet01",
                    spawn_x: 980,
                    spawn_y: 1260,
                })
            } else {
                None
            }
        }
        "LobbyPet01" => (ty >= 34).then_some(PortalTarget {
            zone_map: "LobbySquare02",
            spawn_x: 460,
            spawn_y: 780,
        }),
        _ => None,
    }
}

/// Spacebar (`C->S 650`) tile portal triggers (1-tile wider margin for smooth door entry).
fn detect_portal_action(zone_map: &str, tile_x: u8, tile_y: u8) -> Option<PortalTarget> {
    match zone_map {
        "LobbySquare01" => {
            if (22..=24).contains(&tile_x) && (18..=20).contains(&tile_y) {
                Some(PortalTarget {
                    zone_map: "LobbyCaffe01",
                    spawn_x: 980,
                    spawn_y: 1260,
                })
            } else if tile_x >= 44 && (14..=21).contains(&tile_y) {
                Some(PortalTarget {
                    zone_map: "LobbySquare02",
                    spawn_x: 140,
                    spawn_y: 720,
                })
            } else {
                None
            }
        }
        "LobbyCaffe01" => (tile_y >= 33).then_some(PortalTarget {
            zone_map: "LobbySquare01",
            spawn_x: 940,
            spawn_y: 840,
        }),
        "LobbySquare02" => {
            if tile_x <= 2 && (14..=21).contains(&tile_y) {
                Some(PortalTarget {
                    zone_map: "LobbySquare01",
                    spawn_x: 1700,
                    spawn_y: 700,
                })
            } else if (10..=12).contains(&tile_x) && (16..=18).contains(&tile_y) {
                Some(PortalTarget {
                    zone_map: "LobbyPet01",
                    spawn_x: 980,
                    spawn_y: 1260,
                })
            } else {
                None
            }
        }
        "LobbyPet01" => (tile_y >= 33).then_some(PortalTarget {
            zone_map: "LobbySquare02",
            spawn_x: 460,
            spawn_y: 780,
        }),
        _ => None,
    }
}

fn detect_portal_area(current_zone: &str, to_area: u32) -> Option<PortalTarget> {
    let target = match to_area {
        0 | 6 => PortalTarget {
            zone_map: "LobbySquare01",
            spawn_x: 940,
            spawn_y: 840,
        },
        1 => PortalTarget {
            zone_map: "LobbySquare02",
            spawn_x: 140,
            spawn_y: 720,
        },
        12 => PortalTarget {
            zone_map: "LobbyCaffe01",
            spawn_x: 980,
            spawn_y: 1260,
        },
        18 => PortalTarget {
            zone_map: "LobbyPet01",
            spawn_x: 980,
            spawn_y: 1260,
        },
        _ => return None,
    };
    (target.zone_map != current_zone).then_some(target)
}

/// One owner per square channel. The caller binds the primary and auxiliary
/// connections to the same authenticated player before calling stage_ready.
pub struct PlazaHub {
    config: PlazaConfig,
    cap: u16,
    occupants: BTreeMap<i64, Occupant>,
}

impl PlazaHub {
    pub fn new(config: PlazaConfig, policy: &F5SocialPolicy) -> C4Result<Self> {
        let cap = policy
            .plaza_zones
            .get(&F5PlazaZone::Square)
            .ok_or(C4Error::Disabled)?
            .max_occupants
            .get();
        if usize::from(cap) > CHAT_PLAYER_CAP
            || config.endpoint.ip_u32 == 0
            || config.endpoint.port_u16 == 0
            || config.map.map.is_empty()
            || config.map.theme.is_empty()
        {
            return Err(C4Error::InvalidTransition);
        }
        config.map.encode()?;
        Ok(Self {
            config,
            cap,
            occupants: BTreeMap::new(),
        })
    }

    pub fn occupant_zone(&self, player: i64) -> Option<&str> {
        self.occupants
            .get(&player)
            .map(|entry| entry.zone_map.as_str())
    }

    pub fn is_staged(&self, player: i64) -> bool {
        self.occupants
            .get(&player)
            .is_some_and(|entry| entry.phase == Phase::Staged)
    }

    /// Depart the active Plaza zone in-place while entering `CShopStageNew` on the
    /// Square stream, preserving `zone_map` so Shop exit (`103(20) -> 647`) reloads
    /// the exact Plaza zone the player came from.
    pub fn enter_shop(&mut self, player: i64) -> C4Result<Vec<C4Delivery>> {
        let Some(entry) = self.occupants.get(&player) else {
            return Err(C4Error::InvalidTransition);
        };
        let mut out = Vec::new();
        if entry.phase == Phase::Active {
            let leave = w::PlazaActorLeave {
                square_slot: entry.actor.square_slot,
            }
            .encode()?;
            out = self.broadcast(player, w::PlazaActorLeave::OPCODE, leave);
        }
        let entry = self.occupants.get_mut(&player).expect("checked player");
        entry.phase = Phase::Staged;
        entry.last_position = None;
        Ok(out)
    }

    pub fn enter(
        &mut self,
        player: &Player,
        projection: PlazaProjection,
        body: &[u8],
    ) -> C4Result<C4Delivery> {
        w::PlazaEnter::decode(body)?;
        if player.wire_id == 0
            || player.player_id <= 0
            || self.occupants.contains_key(&player.player_id)
            || self.occupants.values().any(|other| {
                other.actor.player_id == player.wire_id
                    || other.name.eq_ignore_ascii_case(&player.display_name)
            })
        {
            return Err(C4Error::InvalidTransition);
        }
        // Reserve zero for the local movement writer that uses it as an alias.
        let Some(square_slot) = (1..=self.cap).find(|slot| {
            self.occupants
                .values()
                .all(|entry| entry.actor.square_slot != *slot)
        }) else {
            return Ok(C4Delivery::packet(
                player.player_id,
                w::PlazaConnect::OPCODE,
                w::PlazaConnect::Failed.encode()?,
            ));
        };
        let actor = w::PlazaActor {
            square_slot,
            player_id: player.wire_id,
            profile: projection.profile,
            character: projection.character,
            character_variant: projection.character_variant,
            x: projection.x,
            y: projection.y,
            actor_state: 0,
            accessories: projection.accessories,
            extra: w::PlazaBlob::from_inner(&[0])?,
            lookup_key: projection.lookup_key,
            extensions: Vec::new(),
        };
        let initial_zone = self.config.map.map.clone();
        // Reject a projection that would make the next complete list too large.
        let mut roster = self
            .occupants
            .values()
            .filter(|a| a.zone_map == initial_zone)
            .map(|a| a.actor.clone())
            .collect::<Vec<_>>();
        roster.push(actor.clone());
        w::PlazaActors(roster).encode()?;
        if let Some(pet) = &projection.pet {
            pet.encode_blob()?;
            // Also check the combined packet bound.
            Self::cosmetics(&actor, w::PlazaPetDelta::Set(pet.clone())).encode()?;
        }
        let connect = w::PlazaConnect::Endpoint(self.config.endpoint).encode()?;
        self.occupants.insert(
            player.player_id,
            Occupant {
                name: player.display_name.clone(),
                phase: Phase::Connecting,
                zone_map: initial_zone,
                actor,
                local_key: projection.local_key,
                last_position: None,
                pet: projection.pet,
                pet_gate: projection.pet_gate,
                pet_extra_gate: projection.pet_extra_gate,
            },
        );
        Ok(C4Delivery::packet(
            player.player_id,
            w::PlazaConnect::OPCODE,
            connect,
        ))
    }

    /// Called after the transport authenticates the auxiliary connection.
    /// P467 does not establish the original server's 535/103 schedule.
    pub fn stage_ready(&mut self, player: i64) -> C4Result<C4Delivery> {
        self.require(player, Phase::Connecting)?;
        self.occupants
            .get_mut(&player)
            .expect("checked player")
            .phase = Phase::Staged;
        Ok(C4Delivery::square(
            player,
            w::PlazaStage::OPCODE,
            w::PlazaStage::Square.encode()?,
        ))
    }

    /// Dispatch a packet from the bound square session. The caller handles
    /// framing, transition back to its lobby connection, and socket cleanup.
    pub fn dispatch(
        &mut self,
        store: &mut Store,
        player: i64,
        opcode: u32,
        body: &[u8],
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        match opcode {
            w::PlazaLoad::OPCODE => {
                w::PlazaLoad::decode(body)?;
                self.load(player)
            }
            w::PlazaLoaded::OPCODE => {
                w::PlazaLoaded::decode(body)?;
                self.loaded(player)
            }
            w::PlazaPosition::OPCODE => {
                self.movement(player, w::PlazaPosition::decode(body)?.into(), true)
            }
            w::PlazaMove::OPCODE => self.movement(player, w::PlazaMove::decode(body)?, false),
            w::PlazaAction::OPCODE => self.action(player, w::PlazaAction::decode(body)?),
            w::PlazaPortalRequest::OPCODE => {
                self.portal_request(player, w::PlazaPortalRequest::decode(body)?)
            }
            w::PlazaStateRequest::OPCODE => self.state(player, w::PlazaStateRequest::decode(body)?),
            w::PlazaBubbleRequest::OPCODE => {
                self.public_bubble(store, player, w::PlazaBubbleRequest::decode(body)?, now)
            }
            w::PlazaChat::OPCODE => self.chat(store, player, body, now),
            w::PlazaLeave::OPCODE => self.leave(player, w::PlazaLeave::decode(body)?),
            _ => Err(C4Error::Wire),
        }
    }

    fn require(&self, player: i64, phase: Phase) -> C4Result<&Occupant> {
        self.occupants
            .get(&player)
            .filter(|entry| entry.phase == phase)
            .ok_or(C4Error::InvalidTransition)
    }

    fn zone_snapshot(&self, player: i64, zone_map: &str) -> C4Result<Vec<C4Delivery>> {
        let entrant = self
            .occupants
            .get(&player)
            .ok_or(C4Error::InvalidTransition)?;
        let visible = self.occupants.iter().filter(|(id, entry)| {
            **id == player || (entry.phase == Phase::Active && entry.zone_map == zone_map)
        });
        let mut rows = visible
            .clone()
            .map(|(_, entry)| entry.actor.clone())
            .collect::<Vec<_>>();
        rows.sort_by_key(|row| row.square_slot);
        let map_pkt = w::PlazaMap {
            map: zone_map.to_owned(),
            theme: self.config.map.theme.clone(),
            aux: self.config.map.aux,
        };
        let mut out = vec![
            C4Delivery::square(player, w::PlazaMap::OPCODE, map_pkt.encode()?),
            C4Delivery::square(
                player,
                w::PlazaActors::OPCODE,
                w::PlazaActors(rows).encode()?,
            ),
        ];
        for (_, entry) in visible {
            if let Some(delta) = Self::initial_pet(entry, entrant) {
                out.push(C4Delivery::square(
                    player,
                    w::PlazaCosmetics::OPCODE,
                    delta.encode()?,
                ));
            }
        }
        Ok(out)
    }

    fn load(&mut self, player: i64) -> C4Result<Vec<C4Delivery>> {
        let zone_map = self.require(player, Phase::Staged)?.zone_map.clone();
        let out = self.zone_snapshot(player, &zone_map)?;
        let entry = self.occupants.get_mut(&player).expect("checked player");
        entry.phase = Phase::Loading;
        entry.last_position = None;
        Ok(out)
    }

    fn transition_zone(&mut self, player: i64, portal: PortalTarget) -> C4Result<Vec<C4Delivery>> {
        let entry = self.require(player, Phase::Active)?;
        let leave = w::PlazaActorLeave {
            square_slot: entry.actor.square_slot,
        }
        .encode()?;
        let mut out = self.broadcast(player, w::PlazaActorLeave::OPCODE, leave);
        let entry = self.occupants.get_mut(&player).expect("checked player");
        entry.zone_map = portal.zone_map.to_owned();
        entry.actor.x = portal.spawn_x;
        entry.actor.y = portal.spawn_y;
        entry.actor.actor_state = 0;
        entry.phase = Phase::Loading;
        entry.last_position = None;
        out.extend(self.zone_snapshot(player, portal.zone_map)?);
        Ok(out)
    }

    fn loaded(&mut self, player: i64) -> C4Result<Vec<C4Delivery>> {
        if self
            .occupants
            .get(&player)
            .is_some_and(|entry| entry.phase == Phase::Active)
        {
            return Ok(Vec::new());
        }
        let entry = self.require(player, Phase::Loading)?;
        let body = entry.actor.encode()?;
        let mut out = Vec::new();
        for (&id, recipient) in self.visible_peers(player) {
            out.push(C4Delivery::square(id, w::PlazaActor::OPCODE, body.clone()));
            if let Some(delta) = Self::initial_pet(entry, recipient) {
                out.push(C4Delivery::square(
                    id,
                    w::PlazaCosmetics::OPCODE,
                    delta.encode()?,
                ));
            }
        }
        self.occupants
            .get_mut(&player)
            .expect("checked player")
            .phase = Phase::Active;
        Ok(out)
    }

    fn visible_peers(&self, actor: i64) -> impl Iterator<Item = (&i64, &Occupant)> {
        let actor_zone = self
            .occupants
            .get(&actor)
            .map(|entry| entry.zone_map.as_str());
        // Once sent its snapshot, a loading peer in the same zone needs all
        // subsequent deltas so joins and departures during the ACK window are not lost.
        self.occupants.iter().filter(move |(id, entry)| {
            **id != actor
                && entry.phase >= Phase::Loading
                && actor_zone == Some(entry.zone_map.as_str())
        })
    }

    fn broadcast(&self, actor: i64, opcode: u32, body: Vec<u8>) -> Vec<C4Delivery> {
        self.visible_peers(actor)
            .map(|(&id, _)| C4Delivery::square(id, opcode, body.clone()))
            .collect()
    }

    fn movement(
        &mut self,
        player: i64,
        msg: w::PlazaMove,
        periodic: bool,
    ) -> C4Result<Vec<C4Delivery>> {
        if self
            .occupants
            .get(&player)
            .is_some_and(|entry| entry.phase == Phase::Loading)
        {
            // Ignore in-flight ticks sent by the client before processing a 495 zone swap.
            return Ok(Vec::new());
        }
        let entry = self.require(player, Phase::Active)?;
        let slot = entry.actor.square_slot;
        if msg.slot != 0 && msg.slot != slot {
            return Err(C4Error::InvalidTransition);
        }
        if msg.x <= i16::MAX as u16
            && msg.y <= i16::MAX as u16
            && let Some(portal) = detect_portal_walk(&entry.zone_map, msg.x, msg.y)
        {
            return self.transition_zone(player, portal);
        }
        let entry = self.occupants.get_mut(&player).expect("checked player");
        if periodic && entry.last_position.as_ref() == Some(&msg) {
            return Ok(Vec::new());
        }
        let body = w::PlazaMovements(vec![w::PlazaMovement {
            slot: slot as i16,
            action: msg.action as i16,
            x: msg.x as i16,
            y: msg.y as i16,
        }])
        .encode()?;
        if msg.x <= i16::MAX as u16 && msg.y <= i16::MAX as u16 {
            let actor = &mut entry.actor;
            (actor.x, actor.y) = (msg.x, msg.y);
        }
        entry.last_position = periodic.then_some(msg);
        Ok(self.broadcast(player, w::PlazaMovements::OPCODE, body))
    }

    fn action(&mut self, player: i64, msg: w::PlazaAction) -> C4Result<Vec<C4Delivery>> {
        if self
            .occupants
            .get(&player)
            .is_some_and(|entry| entry.phase == Phase::Loading)
        {
            return Ok(Vec::new());
        }
        let entry = self.require(player, Phase::Active)?;
        if msg.slot != 0 && msg.slot != entry.actor.square_slot {
            return Err(C4Error::InvalidTransition);
        }
        if let Some(portal) = detect_portal_action(&entry.zone_map, msg.tile_x, msg.tile_y) {
            return self.transition_zone(player, portal);
        }
        Ok(Vec::new())
    }

    fn portal_request(
        &mut self,
        player: i64,
        msg: w::PlazaPortalRequest,
    ) -> C4Result<Vec<C4Delivery>> {
        if self
            .occupants
            .get(&player)
            .is_some_and(|entry| entry.phase == Phase::Loading)
        {
            return Ok(Vec::new());
        }
        let entry = self.require(player, Phase::Active)?;
        if let Some(portal) = detect_portal_area(&entry.zone_map, msg.to_area) {
            return self.transition_zone(player, portal);
        }
        Ok(Vec::new())
    }

    fn state(&mut self, player: i64, msg: w::PlazaStateRequest) -> C4Result<Vec<C4Delivery>> {
        if self
            .occupants
            .get(&player)
            .is_some_and(|entry| entry.phase == Phase::Loading)
        {
            return Ok(Vec::new());
        }
        if self.require(player, Phase::Active)?.actor.square_slot != msg.slot {
            return Err(C4Error::InvalidTransition);
        }
        let state = msg.state & 0x1f;
        let body = w::PlazaActorState {
            slot: msg.slot,
            state,
        }
        .encode()?;
        self.occupants
            .get_mut(&player)
            .expect("checked player")
            .actor
            .actor_state = state;
        Ok(self.broadcast(player, w::PlazaActorState::OPCODE, body))
    }

    fn public_bubble(
        &self,
        store: &mut Store,
        player: i64,
        msg: w::PlazaBubbleRequest,
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        let entry = self.require(player, Phase::Active)?;
        if msg.local_index != 0 {
            return Err(C4Error::InvalidTransition);
        }
        authorize_plaza_chat(store, player, &msg.message, now)?;
        let bubble = w::PlazaPublicBubble {
            slot: entry.actor.square_slot,
            color: 0,
            message: msg.message,
        }
        .encode()?;
        let mut out = vec![C4Delivery::square(
            player,
            w::PlazaPublicBubble::OPCODE,
            bubble.clone(),
        )];
        for (&id, _) in self.visible_peers(player) {
            match store.can_receive_public_chat(player, id, now) {
                Ok(true) => out.push(C4Delivery::square(
                    id,
                    w::PlazaPublicBubble::OPCODE,
                    bubble.clone(),
                )),
                Ok(false) | Err(crate::accounts::Error::InvalidCredentials) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(out)
    }

    fn chat(
        &self,
        store: &mut Store,
        player: i64,
        request: &[u8],
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        let entry = self.require(player, Phase::Active)?;
        let message = w::room_chat18(request)?;
        let line = format!("{} : {message}", entry.name);
        let text = w::chat28_from18(&entry.name, request)?;
        let bubble = w::PlazaChatBubble {
            line,
            alternate_line: None,
            tint_flag: 0,
            aux: 0,
            force: 0,
        }
        .encode()?;
        authorize_plaza_chat(store, player, &message, now)?;
        let mut out = vec![
            C4Delivery::square(player, w::PlazaChatLine::OPCODE, text.clone()),
            C4Delivery::square(player, w::PlazaChatBubble::OPCODE, bubble.clone()),
        ];
        for (&id, _) in self.visible_peers(player) {
            match store.can_receive_public_chat(player, id, now) {
                Ok(true) => {
                    out.push(C4Delivery::square(
                        id,
                        w::PlazaChatLine::OPCODE,
                        text.clone(),
                    ));
                    out.push(C4Delivery::square(
                        id,
                        w::PlazaChatBubble::OPCODE,
                        bubble.clone(),
                    ));
                }
                Ok(false) | Err(crate::accounts::Error::InvalidCredentials) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(out)
    }

    fn cosmetics(actor: &w::PlazaActor, pet: w::PlazaPetDelta) -> w::PlazaCosmetics {
        w::PlazaCosmetics {
            slot: actor.square_slot,
            flags: actor.actor_state,
            accessories: actor.accessories.clone(),
            extra: actor.extra.clone(),
            pet,
        }
    }

    fn initial_pet(actor: &Occupant, recipient: &Occupant) -> Option<w::PlazaCosmetics> {
        (recipient.pet_gate && actor.pet.is_some())
            .then(|| Self::cosmetics(&actor.actor, Self::pet_delta(actor.pet.as_ref(), recipient)))
    }

    fn pet_delta(pet: Option<&w::PetInfo>, recipient: &Occupant) -> w::PlazaPetDelta {
        if !recipient.pet_gate {
            return w::PlazaPetDelta::FeatureOff;
        }
        match pet {
            Some(pet) if pet.extra.is_some() == recipient.pet_extra_gate => {
                w::PlazaPetDelta::Set(pet.clone())
            }
            _ => w::PlazaPetDelta::Clear,
        }
    }

    pub fn update_cosmetics(
        &mut self,
        player: i64,
        accessories: w::SlotAccessoryPacket,
        pet: Option<w::PetInfo>,
    ) -> C4Result<Vec<C4Delivery>> {
        let entry = self.require(player, Phase::Active)?;
        let zone_map = entry.zone_map.clone();
        let mut actor = entry.actor.clone();
        actor.accessories = accessories;
        let roster = self
            .occupants
            .iter()
            .filter(|(_, a)| a.zone_map == zone_map)
            .map(|(&id, a)| {
                if id == player {
                    actor.clone()
                } else {
                    a.actor.clone()
                }
            })
            .collect();
        w::PlazaActors(roster).encode()?;
        if let Some(pet) = &pet {
            Self::cosmetics(&actor, w::PlazaPetDelta::Set(pet.clone())).encode()?;
        }
        let mut out = Vec::new();
        for (&id, recipient) in self
            .occupants
            .iter()
            .filter(|(_, a)| a.phase >= Phase::Loading && a.zone_map == zone_map)
        {
            let body =
                Self::cosmetics(&actor, Self::pet_delta(pet.as_ref(), recipient)).encode()?;
            out.push(C4Delivery::square(id, w::PlazaCosmetics::OPCODE, body));
        }
        let entry = self.occupants.get_mut(&player).expect("checked player");
        entry.actor = actor;
        entry.pet = pet;
        Ok(out)
    }

    fn leave(&mut self, player: i64, msg: w::PlazaLeave) -> C4Result<Vec<C4Delivery>> {
        let entry = self
            .occupants
            .get(&player)
            .ok_or(C4Error::InvalidTransition)?;
        // P465's explicit exit passes 0; its 535 error path passes 1.
        if msg.selector > 1 || msg.local_key != entry.local_key {
            return Err(C4Error::InvalidTransition);
        }
        let lobby = w::PlazaStage::Lobby.encode()?;
        let mut out = self.disconnect(player)?;
        out.push(C4Delivery::packet(player, w::PlazaStage::OPCODE, lobby));
        Ok(out)
    }

    pub fn disconnect(&mut self, player: i64) -> C4Result<Vec<C4Delivery>> {
        let Some(entry) = self.occupants.remove(&player) else {
            return Ok(Vec::new());
        };
        if entry.phase != Phase::Active {
            return Ok(Vec::new());
        }
        let body = w::PlazaActorLeave {
            square_slot: entry.actor.square_slot,
        }
        .encode()?;
        Ok(self
            .occupants
            .iter()
            .filter(|(_, other)| other.phase >= Phase::Loading && other.zone_map == entry.zone_map)
            .map(|(&id, _)| C4Delivery::square(id, w::PlazaActorLeave::OPCODE, body.clone()))
            .collect())
    }
}
