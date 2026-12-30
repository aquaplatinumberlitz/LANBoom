//! Invariants for the measured KR 00967 character rows delivered by `S->C 51`.
//!
//! This is the KR-specific half of the BnbEmu "rule book" idea.  It validates
//! native catalog metadata; it does not create an upgrade-card mapping or
//! change the selected character at runtime.

#![deny(unsafe_code)]

use kr_wire::kr00967::f4_shop_mypage::SysItemCatalogRecord;
use std::{collections::BTreeMap, io};

pub(crate) const CHARACTER_IDS: &[(u32, u32)] = &[(2, 11), (120, 131), (150, 151), (3000, 3004)];

fn expected_character_ids() -> impl Iterator<Item = u32> {
    CHARACTER_IDS.iter().flat_map(|&(start, end)| start..=end)
}

/// Validate the character rows after `LoadedShopSsi1Catalog` has added any
/// measured LANBoom fallback rows.  Every playable character must resolve to
/// exactly one `item_type=16` record.  The four KR rows 8..11 have a measured
/// native selector (`field_68=char_id`, `field_80=3`) that must stay intact.
pub(crate) fn validate_character_catalog(
    records: &BTreeMap<u32, SysItemCatalogRecord>,
) -> io::Result<()> {
    for char_id in expected_character_ids() {
        let matches: Vec<&SysItemCatalogRecord> = records
            .values()
            .filter(|record| record.item_type == 16 && record.field_56 == char_id)
            .collect();
        if matches.len() != 1 {
            return Err(io::Error::other(format!(
                "KR 00967 character {char_id} has {} item_type=16 catalog rows",
                matches.len()
            )));
        }
        let record = matches[0];
        if record.icon.is_empty() || record.name.is_empty() {
            return Err(io::Error::other(format!(
                "KR 00967 character {char_id} has empty icon or name"
            )));
        }
        if (8..=11).contains(&char_id) && (record.field_68 != char_id || record.field_80 != 3) {
            return Err(io::Error::other(format!(
                "KR 00967 character {char_id} has invalid native selector metadata"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(item_id: u32, char_id: u32, field_68: u32, field_80: u32) -> SysItemCatalogRecord {
        SysItemCatalogRecord {
            item_id,
            item_type: 16,
            icon: b"Item/Bomber2".to_vec(),
            field_56: char_id,
            field_68,
            field_80,
            name: format!("Bomber {char_id}").into_bytes(),
            rarity_grade: 0,
            field_128: 0,
            field_140: 0,
        }
    }

    fn complete_catalog() -> BTreeMap<u32, SysItemCatalogRecord> {
        expected_character_ids()
            .enumerate()
            .map(|(index, char_id)| {
                let (field_68, field_80) = if (8..=11).contains(&char_id) {
                    (char_id, 3)
                } else {
                    (0, 0)
                };
                (
                    index as u32 + 1,
                    row(index as u32 + 1, char_id, field_68, field_80),
                )
            })
            .collect()
    }

    #[test]
    fn accepts_every_measured_character_group_and_special_selector_rows() {
        validate_character_catalog(&complete_catalog()).expect("catalog invariants");
    }

    #[test]
    fn rejects_missing_duplicate_and_bad_special_metadata() {
        let mut missing = complete_catalog();
        missing.retain(|_, record| record.field_56 != 120);
        assert!(validate_character_catalog(&missing).is_err());

        let mut duplicate = complete_catalog();
        duplicate.insert(99_999, row(99_999, 120, 0, 0));
        assert!(validate_character_catalog(&duplicate).is_err());

        let mut bad = complete_catalog();
        let record = bad.get_mut(&7).expect("character 8 row");
        record.field_68 = 0;
        assert!(validate_character_catalog(&bad).is_err());
    }

    #[test]
    fn rejects_non_character_rows_for_required_character_ids() {
        let mut records = complete_catalog();
        records.get_mut(&1).expect("row").item_type = 14;
        assert!(validate_character_catalog(&records).is_err());
    }
}
