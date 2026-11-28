use kr_wire::CodecError;
use kr_wire::kr00967::cosmetics::{
    CatalogCategory, CosmeticTarget, MeasuredProjection, PET_VISUAL_ANCHORS, Pet428HeaderCandidate,
    PetVisualSite, ProjectionError, ProjectionStatus, ProjectionSurface,
    SLOT_ACCESSORY_106_ANCHORS, SlotAssignment, VisualProjectionAnchorStatus,
};

#[test]
fn static_anchors_do_not_enable_cosmetic_projection() {
    use ProjectionSurface::{KrWire, Own291, RoomSlot, Start121};

    let character = CosmeticTarget::Character;
    assert_eq!(
        character.spec().catalog_category,
        Some(CatalogCategory::Character)
    );
    assert_eq!(character.spec().slot, SlotAssignment::Preset("character"));
    let measured = [
        (KrWire, MeasuredProjection::Character92),
        (Start121, MeasuredProjection::CharacterStart121),
        (RoomSlot, MeasuredProjection::CharacterRoomSlot),
    ];
    assert_eq!(character.measured_surfaces().collect::<Vec<_>>(), measured);
    for (surface, route) in measured {
        assert_eq!(
            character.projection_status(surface),
            ProjectionStatus::Measured
        );
        assert_eq!(
            character.validate_slot_projection("character", surface),
            Ok(route)
        );
        assert_eq!(
            character.validate_slot_projection("cosmetic.char", surface),
            Err(ProjectionError::SlotMismatch {
                target: character,
                surface,
            })
        );
    }

    assert_eq!(
        CosmeticTarget::Avatar.spec().slot,
        SlotAssignment::Proposed("cosmetic.avatar")
    );
    assert_eq!(
        CosmeticTarget::Hat.spec().slot,
        SlotAssignment::Fixture {
            token: "head",
            input: "runtime_fixtures",
        }
    );
    assert_eq!(
        CosmeticTarget::Collection.spec().slot,
        SlotAssignment::Unassigned
    );
    for &target in CosmeticTarget::ALL {
        for surface in ProjectionSurface::ALL {
            if target == character && surface != Own291 {
                continue;
            }
            let slot = target.spec().slot.token().unwrap_or("character");
            assert_eq!(
                target.projection_status(surface),
                ProjectionStatus::Unmeasured
            );
            assert_eq!(
                target.validate_slot_projection(slot, surface),
                Err(ProjectionError::Unmeasured { target, surface })
            );
        }
    }
}

#[test]
fn slot_accessory_106_pins_ida_readers_offsets_and_guards() {
    let [anchor] = SLOT_ACCESSORY_106_ANCHORS else {
        panic!("expected one accessory layout for room 106");
    };
    assert_eq!(anchor.opcode, 106);
    assert_eq!(anchor.set_player_reader_va, 0xAE3360);
    assert_eq!(anchor.slot_accessory_reader_va, 0xAE3950);
    assert_eq!(anchor.accessory_subobject_offset, 0x5C);
    assert_eq!(anchor.slot_stride, 0x318);

    assert_eq!(anchor.vector_a.count_offset, 0x08);
    assert_eq!(anchor.vector_a.column_offsets, [0x0C, 0x18]);
    assert_eq!(anchor.vector_a_projected_slots, 9);
    assert_eq!(anchor.vector_b.count_offset, 0x24);
    assert_eq!(anchor.vector_b.column_offsets, [0x28, 0x34, 0x40]);
    assert_eq!(anchor.vector_c.count_offset, 0x58);
    assert_eq!(anchor.vector_c.column_offsets, [0x5C, 0x68, 0x74]);
    assert_eq!(anchor.vector_c_asset_pattern, "AvatarDeco/%s");
    assert_eq!(anchor.bomb_vector_offset, 0x8C);
    assert_eq!(anchor.bomb_triple_stride, 12);
    assert_eq!(anchor.bomb_assets, ["BombDeco", "BombExplosion"]);
    assert_eq!(
        (anchor.key.subobject_offset, anchor.key.slot_record_offset),
        (0x80, 0x2B8)
    );
    assert_eq!(
        (anchor.aux.subobject_offset, anchor.aux.slot_record_offset),
        (0x84, 0x2C4)
    );
    assert_eq!(anchor.guards.pet_va, 0x646A70);
    assert_eq!(anchor.guards.bomb_count_va, 0x721CB0);
    assert_eq!(anchor.guards.key_lookup_va, 0x801790);
    assert_eq!(anchor.guards.optional_pair_va, 0x844650);
    assert_eq!(anchor.guards.optional_tail_va, 0x826E60);
}

#[test]
fn pet_visual_anchors_pin_the_shared_reader_and_three_routes() {
    let [reader, room, start, update] = PET_VISUAL_ANCHORS else {
        panic!("expected the petInfo reader, room refresh, start list, and update");
    };
    assert_eq!(reader.opcode, None);
    assert_eq!(
        reader.site,
        PetVisualSite::PetInfoReader {
            reader_va: 0x1405920,
            record_size: 120,
        }
    );
    assert_eq!(room.opcode, Some(106));
    assert_eq!(
        room.site,
        PetVisualSite::Room106Refresh {
            refresh_path: [0xD62460, 0xD62670, 0xCCAF20, 0xB932E0],
            table_lookup_va: 0x1407460,
            asset_table: "Pet/PetTable",
        }
    );
    assert_eq!(start.opcode, Some(121));
    assert_eq!(
        start.site,
        PetVisualSite::Start121List {
            reader_va: 0xDC7F30,
            guard_va: 0x646A70,
            count_width_bytes: 2,
            room_slot_width_bytes: 4,
            actor_builder_va: 0xE19060,
        }
    );
    assert_eq!(update.opcode, Some(428));
    assert_eq!(update.opcode, Some(Pet428HeaderCandidate::OPCODE));
    assert_eq!(
        update.site,
        PetVisualSite::Update428 {
            reader_va: 0xD60B50,
            guard_va: 0x646A70,
            game_callback_va: 0xD60CB0,
        }
    );
}

#[test]
fn projection_anchors_and_pet_header_reference_pending_capture_evidence() {
    const EVIDENCE: &str = "docs/evidence/content/f4-cosmetics-visual-projection-re.json";
    let pending = VisualProjectionAnchorStatus::StaticCandidatePendingCapture;
    for anchor in SLOT_ACCESSORY_106_ANCHORS {
        assert_eq!(anchor.evidence, EVIDENCE);
        assert_eq!(anchor.status, pending);
    }
    for anchor in PET_VISUAL_ANCHORS {
        assert_eq!(anchor.evidence, EVIDENCE);
        assert_eq!(anchor.status, pending);
    }
    assert_eq!(Pet428HeaderCandidate::EVIDENCE, EVIDENCE);
    assert_eq!(Pet428HeaderCandidate::STATUS, pending);
}

#[test]
fn pet_428_header_round_trips_exact_le_bytes() {
    // Synthetic decoded headers exercise both branches and preserve raw u8 flags.
    for (room_slot, present, bytes) in [
        (0, 0, [0x00, 0x00, 0x00]),
        (0x1234, 1, [0x34, 0x12, 0x01]),
        (u16::MAX, u8::MAX, [0xFF, 0xFF, 0xFF]),
    ] {
        let header = Pet428HeaderCandidate { room_slot, present };
        assert_eq!(header.encode_header(), bytes);
        assert_eq!(Pet428HeaderCandidate::decode_header(&bytes), Ok(header));
    }
}

#[test]
fn pet_428_header_rejects_truncation_and_trailing_bytes() {
    for present in [0, 2] {
        let bytes = [0x34, 0x12, present, 0xA5];
        for len in 0..3 {
            assert_eq!(
                Pet428HeaderCandidate::decode_header(&bytes[..len]),
                Err(CodecError::TruncatedEof)
            );
        }
        assert_eq!(
            Pet428HeaderCandidate::decode_header(&bytes),
            Err(CodecError::InvalidLength)
        );
    }
}
