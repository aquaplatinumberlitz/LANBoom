//! Packet 585: initial roster and idle refresh after returning from Shop.
//! The caller owns the lock, handles phase checks and publishes the batches.
use super::*;

fn append_pet_428(
    packets: &mut Vec<(String, Reply)>,
    label: &str,
    slot: u8,
    pet: Option<&wire::PetInfo>,
) -> io::Result<()> {
    if let Some(pet) = pet {
        packets.push((
            label.into(),
            packet(
                wire::Pet428Projection::OPCODE,
                wire::Pet428Projection {
                    room_slot: u16::from(slot),
                    present: 1,
                    pet: Some(pet.clone()),
                }
                .encode()?,
            ),
        ));
    }
    Ok(())
}

impl Session {
    pub(super) fn initial_room_setup(
        &self,
        r: &Runtime,
        next: &Room,
        m: &Member,
        effects: &mut Vec<(u32, Batch)>,
        roster_pairs: &mut Vec<(Membership, Membership)>,
    ) -> io::Result<()> {
        // The creator can click as soon as 110 arrives. The picker
        // snapshots 238/117 and the mode filter; later updates leave
        // an already open dialog empty. Publish the whole solo
        // co-op roster without the legacy fixture timers.
        let coop_creator = r.rules.c2_c3.utilities
            && next.members.len() == 1
            && next.host == Some(self.identity)
            && r.maps.is_some()
            && matches!(r.wire_room_mode(), Some(14 | 16));
        // Even Monster and AI guests show Forest07 (8 seats) until 117.
        // Keep the roster order and final write fence, without pausing
        // between snapshots while the player can already click Ready.
        let catalog_guest = r.rules.c2_c3.utilities
            && r.maps.is_some()
            && next.host.is_some_and(|id| id != self.identity)
            && matches!(r.room_mode(), Some(0 | 12 | 14 | 16));
        let immediate = coop_creator || catalog_guest;
        let peer_delay = if catalog_guest { 0 } else { 3000 };
        let mut own_packets = vec![("own106".into(), r.player_for(next, m, next.host)?)];
        append_pet_428(&mut own_packets, "own428", m.slot, m.pet.as_ref())?;
        effects.push((
            self.identity,
            Runtime::member_batch(m.key, None, 0, own_packets),
        ));
        effects.push((
            self.identity,
            Runtime::member_batch(
                m.key,
                None,
                if immediate { 0 } else { 2000 },
                vec![("own110".into(), r.slot_for(next, m, next.host)?)],
            ),
        ));
        for peer in next.members.values() {
            if peer.key != m.key && !r.rostered.contains(&(m.key, peer.key)) {
                let mut peer_packets =
                    vec![("peer106".into(), r.player_for(next, peer, next.host)?)];
                append_pet_428(&mut peer_packets, "peer428", peer.slot, peer.pet.as_ref())?;
                let mut batch = Runtime::member_batch(m.key, None, peer_delay, peer_packets);
                batch.subject = Some(peer.key);
                effects.push((self.identity, batch));
                roster_pairs.push((m.key, peer.key));
            }
        }
        for peer in Runtime::transport_representatives(next.members.values()) {
            if peer.key != m.key
                && r.requested.contains(&peer.key)
                && !r.rostered.contains(&(peer.key, m.key))
            {
                let mut peer_packets = vec![("peer106".into(), r.player_for(next, m, next.host)?)];
                append_pet_428(&mut peer_packets, "peer428", m.slot, m.pet.as_ref())?;
                let mut batch = Runtime::member_batch(peer.key, None, peer_delay, peer_packets);
                batch.subject = Some(m.key);
                roster_pairs.push((peer.key, m.key));
                effects.push((peer.key.identity, batch));
            }
        }
        let mut final_batch = Runtime::member_batch(
            m.key,
            None,
            if immediate { 0 } else { 4000 },
            vec![
                ("table238".into(), r.reply(Template::Table238, None)),
                ("map117".into(), r.reply(Template::Map117, None)),
            ],
        );
        final_batch.packets.extend(r.waiting_projections(m)?);
        final_batch.setup = Some(m.key);
        effects.push((self.identity, final_batch));
        Ok(())
    }

    // Only the returning member receives the refreshed slots. Unlike a
    // fresh setup this does not change the roster or mark setup complete.
    pub(super) fn waiting_room_snapshot(
        &self,
        r: &Runtime,
        next: &Room,
        m: &Member,
    ) -> io::Result<Vec<(u32, Batch)>> {
        let mut resync_effects = Vec::new();
        let mut own_packets = vec![("own106".into(), r.player_for(next, m, next.host)?)];
        append_pet_428(&mut own_packets, "own428", m.slot, m.pet.as_ref())?;
        resync_effects.push((
            self.identity,
            Runtime::member_batch(m.key, None, 0, own_packets),
        ));
        resync_effects.push((
            self.identity,
            Runtime::member_batch(
                m.key,
                None,
                0,
                vec![("own110".into(), r.slot_for(next, m, next.host)?)],
            ),
        ));
        let mut peers: Vec<_> = next.members.values().filter(|p| p.key != m.key).collect();
        peers.sort_by_key(|p| p.slot);
        for peer in peers {
            let mut peer_packets = vec![("peer106".into(), r.player_for(next, peer, next.host)?)];
            append_pet_428(&mut peer_packets, "peer428", peer.slot, peer.pet.as_ref())?;
            peer_packets.push(("peer110".into(), r.slot_for(next, peer, next.host)?));
            let mut batch = Runtime::member_batch(m.key, None, 0, peer_packets);
            batch.subject = Some(peer.key);
            resync_effects.push((self.identity, batch));
        }
        let mut final_batch = Runtime::member_batch(
            m.key,
            None,
            0,
            vec![
                ("table238".into(), r.reply(Template::Table238, None)),
                ("map117".into(), r.reply(Template::Map117, None)),
            ],
        );
        final_batch.packets.extend(r.waiting_projections(m)?);
        resync_effects.push((self.identity, final_batch));
        Ok(resync_effects)
    }
}
