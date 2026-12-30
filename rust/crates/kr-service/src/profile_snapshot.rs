//! Read-only effective account state shared by room, item and projection code.
//!
//! The snapshot is assembled at one point in time. It carries no mutation
//! methods and does not resolve a different KR character; `character` is the
//! persisted preference supplied by the caller.

use crate::{
    accounts::{CharacterPreference, EquippedItem, InventoryItem, PlayerProfile, ShopCatalog},
    profile_rules::{self, ProfileRuleError},
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CatalogMetadata {
    pub item_count: usize,
    pub validated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EffectiveProfileSnapshot {
    pub profile: PlayerProfile,
    pub inventory: Vec<InventoryItem>,
    pub equipped: Vec<EquippedItem>,
    pub character: CharacterPreference,
    pub catalog: CatalogMetadata,
}

impl EffectiveProfileSnapshot {
    /// Assemble and validate one immutable profile view.
    pub fn from_parts(
        profile: PlayerProfile,
        inventory: Vec<InventoryItem>,
        equipped: Vec<EquippedItem>,
        character: CharacterPreference,
        catalog: &ShopCatalog,
        now: i64,
    ) -> Result<Self, ProfileSnapshotError> {
        crate::accounts::Validate::validate(catalog)
            .map_err(|_| ProfileSnapshotError::InvalidCatalog)?;
        if profile.player_id != character.player_id {
            return Err(ProfileSnapshotError::PlayerMismatch);
        }
        if inventory.iter().any(|item| item.quantity < 0) {
            return Err(ProfileSnapshotError::InvalidQuantity);
        }
        profile_rules::validate_equipped_profile(&inventory, &equipped, catalog, now)
            .map_err(ProfileSnapshotError::InvalidEquipment)?;
        Ok(Self {
            profile,
            inventory,
            equipped,
            character,
            catalog: CatalogMetadata {
                item_count: catalog.items.len(),
                validated: true,
            },
        })
    }

    pub fn active_item(&self, sku_id: &str, now: i64) -> Option<&InventoryItem> {
        profile_rules::active_owned(&self.inventory, sku_id, now)
    }

    pub fn quantity(&self, sku_id: &str, now: i64) -> i64 {
        self.active_item(sku_id, now)
            .map_or(0, |item| item.quantity)
    }

    pub fn equipped_skus(&self) -> impl Iterator<Item = &str> {
        self.equipped.iter().map(|item| item.sku_id.as_str())
    }

    /// Build the neutral appearance projection shared by native KR and future
    /// profile adapters. Native wire encoding remains in account_serving.
    pub fn appearance_projection(
        &self,
        metadata: impl IntoIterator<Item = AppearanceMetadata>,
    ) -> AppearanceProjection {
        AppearanceProjection::from_snapshot(self, metadata)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileSnapshotError {
    InvalidCatalog,
    PlayerMismatch,
    InvalidQuantity,
    InvalidEquipment(ProfileRuleError),
}

impl std::fmt::Display for ProfileSnapshotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCatalog => f.write_str("profile snapshot catalog is invalid"),
            Self::PlayerMismatch => {
                f.write_str("profile and character preference belong to different players")
            }
            Self::InvalidQuantity => f.write_str("profile inventory contains a negative quantity"),
            Self::InvalidEquipment(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for ProfileSnapshotError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppearanceKind {
    Nameplate,
    Fanfare,
    Pet,
    Character,
    Cosmetic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppearanceMetadata {
    pub sku_id: String,
    pub kind: AppearanceKind,
    pub layer: String,
    pub field_68: u32,
    pub field_80: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppearanceProjection {
    pub character_key: u16,
    pub equipped_skus: Vec<String>,
    pub layers: BTreeMap<String, (u32, u32)>,
    pub nameplate_sku: Option<String>,
    pub fanfare_sku: Option<String>,
    pub pet_sku: Option<String>,
}

impl AppearanceProjection {
    fn from_snapshot(
        snapshot: &EffectiveProfileSnapshot,
        metadata: impl IntoIterator<Item = AppearanceMetadata>,
    ) -> Self {
        let equipped: std::collections::BTreeSet<&str> = snapshot.equipped_skus().collect();
        let mut projection = Self {
            character_key: snapshot.character.character_key,
            equipped_skus: equipped.iter().map(|sku| (*sku).to_owned()).collect(),
            ..Self::default()
        };
        for item in metadata {
            if !equipped.contains(item.sku_id.as_str()) {
                continue;
            }
            projection
                .layers
                .insert(item.layer.clone(), (item.field_68, item.field_80));
            match item.kind {
                AppearanceKind::Nameplate => projection.nameplate_sku = Some(item.sku_id),
                AppearanceKind::Fanfare => projection.fanfare_sku = Some(item.sku_id),
                AppearanceKind::Pet => projection.pet_sku = Some(item.sku_id),
                AppearanceKind::Character | AppearanceKind::Cosmetic => {}
            }
        }
        projection
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{ItemGrant, ShopCategory, ShopItem};

    fn snapshot() -> EffectiveProfileSnapshot {
        let profile = PlayerProfile {
            player_id: 7,
            exp: 10,
            level: 2,
            lucci: 20,
            version: 1,
        };
        let inventory = vec![InventoryItem {
            sku_id: "badge.red".into(),
            grant_kind: "permanent".into(),
            quantity: 1,
            expires_at: None,
            acquired_at: 1,
            updated_at: 1,
            active: true,
            equipped_slots: vec!["badge".into()],
        }];
        let equipped = vec![EquippedItem {
            slot: "badge".into(),
            sku_id: "badge.red".into(),
            equipped_at: 1,
        }];
        let character = CharacterPreference {
            player_id: 7,
            character_key: 8,
            revision: 3,
        };
        let catalog = ShopCatalog {
            items: vec![ShopItem {
                sku_id: "badge.red".into(),
                category: ShopCategory::Decoration,
                price_lucci: 1,
                grant: ItemGrant::Permanent,
                equip_slot: Some("badge".into()),
                enabled: true,
            }],
        };
        EffectiveProfileSnapshot::from_parts(profile, inventory, equipped, character, &catalog, 2)
            .unwrap()
    }

    #[test]
    fn snapshot_is_validated_once_and_projects_appearance_layers() {
        let snap = snapshot();
        assert!(snap.catalog.validated);
        assert_eq!(snap.quantity("badge.red", 2), 1);
        let projected = snap.appearance_projection([AppearanceMetadata {
            sku_id: "badge.red".into(),
            kind: AppearanceKind::Nameplate,
            layer: "badge".into(),
            field_68: 4,
            field_80: 12,
        }]);
        assert_eq!(projected.character_key, 8);
        assert_eq!(projected.layers["badge"], (4, 12));
        assert_eq!(projected.nameplate_sku.as_deref(), Some("badge.red"));
    }
}
