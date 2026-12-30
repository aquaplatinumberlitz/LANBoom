//! Shared ownership, expiry, quantity and equipment-slot validation.
//!
//! This is a server-side invariant layer. It does not add a KR packet or change
//! the native compatibility path; callers use it before projecting a profile
//! or allowing an item action.

use crate::accounts::{EquippedItem, InventoryItem, ShopCatalog};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileRuleError {
    UnknownSku(String),
    NotOwned(String),
    Expired(String),
    NonPositiveQuantity(String),
    InsufficientQuantity {
        sku_id: String,
        have: i64,
        need: i64,
    },
    SlotMismatch {
        sku_id: String,
        expected: String,
        actual: String,
    },
    DuplicateSlot(String),
}

impl fmt::Display for ProfileRuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSku(sku) => write!(f, "unknown profile SKU: {sku}"),
            Self::NotOwned(sku) => write!(f, "profile SKU is not owned: {sku}"),
            Self::Expired(sku) => write!(f, "profile SKU is expired: {sku}"),
            Self::NonPositiveQuantity(sku) => {
                write!(f, "profile SKU has non-positive quantity: {sku}")
            }
            Self::InsufficientQuantity { sku_id, have, need } => {
                write!(f, "profile SKU {sku_id} quantity {have} is below {need}")
            }
            Self::SlotMismatch {
                sku_id,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "profile SKU {sku_id} slot {actual} disagrees with {expected}"
                )
            }
            Self::DuplicateSlot(slot) => write!(f, "duplicate equipped profile slot: {slot}"),
        }
    }
}

impl std::error::Error for ProfileRuleError {}

/// Returns an active owned row with a positive quantity.
pub fn active_owned<'a>(
    inventory: &'a [InventoryItem],
    sku_id: &str,
    now: i64,
) -> Option<&'a InventoryItem> {
    inventory.iter().find(|item| {
        item.sku_id == sku_id
            && item.quantity > 0
            && item.active
            && item.expires_at.is_none_or(|expires_at| expires_at > now)
    })
}

pub fn require_owned<'a>(
    inventory: &'a [InventoryItem],
    sku_id: &str,
    quantity: i64,
    now: i64,
) -> Result<&'a InventoryItem, ProfileRuleError> {
    if quantity <= 0 {
        return Err(ProfileRuleError::NonPositiveQuantity(sku_id.to_owned()));
    }
    let Some(item) = inventory.iter().find(|item| item.sku_id == sku_id) else {
        return Err(ProfileRuleError::NotOwned(sku_id.to_owned()));
    };
    if !item.active || item.expires_at.is_some_and(|expires_at| expires_at <= now) {
        return Err(ProfileRuleError::Expired(sku_id.to_owned()));
    }
    if item.quantity < quantity {
        return Err(ProfileRuleError::InsufficientQuantity {
            sku_id: sku_id.to_owned(),
            have: item.quantity,
            need: quantity,
        });
    }
    Ok(item)
}

/// Validate every equipped row against the owned, active inventory and the
/// catalog slot. This is deliberately independent of optional equipment rules.
pub fn validate_equipped_profile(
    inventory: &[InventoryItem],
    equipped: &[EquippedItem],
    catalog: &ShopCatalog,
    now: i64,
) -> Result<(), ProfileRuleError> {
    let mut slots = std::collections::BTreeSet::new();
    for item in equipped {
        if !slots.insert(item.slot.as_str()) {
            return Err(ProfileRuleError::DuplicateSlot(item.slot.clone()));
        }
        let Some(catalog_item) = catalog.item(&item.sku_id) else {
            return Err(ProfileRuleError::UnknownSku(item.sku_id.clone()));
        };
        let Some(expected) = catalog_item.equip_slot.as_deref() else {
            return Err(ProfileRuleError::SlotMismatch {
                sku_id: item.sku_id.clone(),
                expected: "bag-only".into(),
                actual: item.slot.clone(),
            });
        };
        if expected != item.slot {
            return Err(ProfileRuleError::SlotMismatch {
                sku_id: item.sku_id.clone(),
                expected: expected.into(),
                actual: item.slot.clone(),
            });
        }
        require_owned(inventory, &item.sku_id, 1, now)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{ItemGrant, ShopCategory, ShopItem};

    fn item(sku_id: &str, quantity: i64, expires_at: Option<i64>, active: bool) -> InventoryItem {
        InventoryItem {
            sku_id: sku_id.into(),
            grant_kind: "permanent".into(),
            quantity,
            expires_at,
            acquired_at: 1,
            updated_at: 1,
            active,
            equipped_slots: vec![],
        }
    }

    fn catalog() -> ShopCatalog {
        ShopCatalog {
            items: vec![ShopItem {
                sku_id: "hat.red".into(),
                category: ShopCategory::Decoration,
                price_lucci: 1,
                grant: ItemGrant::Permanent,
                equip_slot: Some("head".into()),
                enabled: true,
            }],
        }
    }

    #[test]
    fn ownership_validator_distinguishes_expiry_and_quantity() {
        let inv = vec![item("hat.red", 1, Some(100), true)];
        assert!(require_owned(&inv, "hat.red", 1, 99).is_ok());
        assert!(matches!(
            require_owned(&inv, "hat.red", 2, 99),
            Err(ProfileRuleError::InsufficientQuantity { .. })
        ));
        assert_eq!(
            require_owned(&inv, "hat.red", 1, 100),
            Err(ProfileRuleError::Expired("hat.red".into()))
        );
    }

    #[test]
    fn equipped_validator_checks_catalog_slot_and_ownership() {
        let inv = vec![item("hat.red", 1, None, true)];
        let equipped = vec![EquippedItem {
            slot: "head".into(),
            sku_id: "hat.red".into(),
            equipped_at: 1,
        }];
        assert_eq!(
            validate_equipped_profile(&inv, &equipped, &catalog(), 2),
            Ok(())
        );
        let wrong = vec![EquippedItem {
            slot: "face".into(),
            sku_id: "hat.red".into(),
            equipped_at: 1,
        }];
        assert!(matches!(
            validate_equipped_profile(&inv, &wrong, &catalog(), 2),
            Err(ProfileRuleError::SlotMismatch { .. })
        ));
    }
}
