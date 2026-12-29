//! Opt-in server-side equipment rules inspired by the BnbEmu profile boundary.
//!
//! The KR catalog and wire IDs remain authoritative.  This module only adds a
//! typed rule table for deployments that have measured a mapping.  It keeps a
//! character/item ID separate from `sub_slot`, validates the category before a
//! rule can be loaded, and resolves effects from owned *and equipped* profile
//! state on the server.  An empty table therefore preserves the existing KR
//! compatibility path.

#![deny(unsafe_code)]

use crate::accounts::{EquippedItem, InventoryItem, ShopCatalog, ShopCategory, Validate};
use std::{collections::BTreeMap, fmt};

/// Deliberately small bound: `sub_slot` is a routing discriminator, not an ID
/// or an arbitrary inventory index.
pub const MAX_SUB_SLOT: u8 = 31;
/// This table is an opt-in architectural adaptation, not KR-confirmed data.
pub const SOURCE: &str = "emu_choice";
pub const STATUS: &str = "design";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuleCategory {
    Character,
    ItemEffect,
    Cosmetic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SlotClass {
    Character,
    Item,
    Cosmetic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleTarget {
    Character {
        base_char_id: u16,
        evolved_char_id: u16,
    },
    ItemEffect {
        item_id: u32,
        effect_id: u16,
    },
    Cosmetic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipmentRule {
    pub sku_id: String,
    pub category: RuleCategory,
    pub slot_class: SlotClass,
    pub slot: String,
    /// This field is intentionally independent from `base_char_id`,
    /// `evolved_char_id`, and `item_id`.
    pub sub_slot: u8,
    pub target: RuleTarget,
}

impl EquipmentRule {
    pub fn new(
        sku_id: impl Into<String>,
        category: RuleCategory,
        slot_class: SlotClass,
        slot: impl Into<String>,
        sub_slot: u8,
        target: RuleTarget,
    ) -> Result<Self, RuleError> {
        let rule = Self {
            sku_id: sku_id.into(),
            category,
            slot_class,
            slot: slot.into(),
            sub_slot,
            target,
        };
        rule.validate()?;
        Ok(rule)
    }

    pub fn character_card(
        sku_id: impl Into<String>,
        slot: impl Into<String>,
        sub_slot: u8,
        base_char_id: u16,
        evolved_char_id: u16,
    ) -> Result<Self, RuleError> {
        Self::new(
            sku_id,
            RuleCategory::Character,
            SlotClass::Character,
            slot,
            sub_slot,
            RuleTarget::Character {
                base_char_id,
                evolved_char_id,
            },
        )
    }

    pub fn item_effect(
        sku_id: impl Into<String>,
        slot: impl Into<String>,
        sub_slot: u8,
        item_id: u32,
        effect_id: u16,
    ) -> Result<Self, RuleError> {
        Self::new(
            sku_id,
            RuleCategory::ItemEffect,
            SlotClass::Item,
            slot,
            sub_slot,
            RuleTarget::ItemEffect { item_id, effect_id },
        )
    }

    pub fn cosmetic(
        sku_id: impl Into<String>,
        slot: impl Into<String>,
        sub_slot: u8,
    ) -> Result<Self, RuleError> {
        Self::new(
            sku_id,
            RuleCategory::Cosmetic,
            SlotClass::Cosmetic,
            slot,
            sub_slot,
            RuleTarget::Cosmetic,
        )
    }

    fn validate(&self) -> Result<(), RuleError> {
        if self.sku_id.is_empty() || self.sku_id.len() > 64 {
            return Err(RuleError::InvalidSku);
        }
        if !self
            .sku_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        {
            return Err(RuleError::InvalidSku);
        }
        if self.slot.is_empty() || self.slot.len() > 32 {
            return Err(RuleError::InvalidSlot);
        }
        if !self
            .slot
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        {
            return Err(RuleError::InvalidSlot);
        }
        if self.sub_slot > MAX_SUB_SLOT {
            return Err(RuleError::InvalidSubSlot);
        }
        let valid_pair = matches!(
            (self.category, self.slot_class),
            (RuleCategory::Character, SlotClass::Character)
                | (RuleCategory::ItemEffect, SlotClass::Item)
                | (RuleCategory::Cosmetic, SlotClass::Cosmetic)
        );
        if !valid_pair {
            return Err(RuleError::CategorySlotMismatch);
        }
        let valid_target = matches!(
            (self.category, self.target),
            (RuleCategory::Character, RuleTarget::Character { .. })
                | (
                    RuleCategory::ItemEffect,
                    RuleTarget::ItemEffect { item_id: 1.., .. }
                )
                | (RuleCategory::Cosmetic, RuleTarget::Cosmetic)
        );
        if !valid_target {
            return Err(RuleError::CategoryTargetMismatch);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleError {
    InvalidSku,
    InvalidSlot,
    InvalidSubSlot,
    CategorySlotMismatch,
    CategoryTargetMismatch,
    DuplicateSku,
    DuplicateSlot,
    MissingRule(String),
    CatalogSlotMismatch { sku_id: String },
    CatalogInvalid,
    UnknownEquippedSku(String),
    SlotMismatch { sku_id: String },
    NotOwned(String),
    ConflictingCharacterRules,
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSku => f.write_str("invalid equipment rule SKU"),
            Self::InvalidSlot => f.write_str("invalid equipment rule slot"),
            Self::InvalidSubSlot => f.write_str("invalid equipment rule sub_slot"),
            Self::CategorySlotMismatch => f.write_str("rule category and slot class disagree"),
            Self::CategoryTargetMismatch => f.write_str("rule category and target disagree"),
            Self::DuplicateSku => f.write_str("duplicate equipment rule SKU"),
            Self::DuplicateSlot => f.write_str("duplicate equipment rule slot/sub_slot"),
            Self::MissingRule(sku) => write!(f, "catalog item has no equipment rule: {sku}"),
            Self::CatalogSlotMismatch { sku_id } => {
                write!(f, "catalog slot disagrees with equipment rule: {sku_id}")
            }
            Self::CatalogInvalid => f.write_str("invalid shop catalog"),
            Self::UnknownEquippedSku(sku) => write!(f, "equipped SKU has no rule: {sku}"),
            Self::SlotMismatch { sku_id } => {
                write!(f, "equipped slot disagrees with rule: {sku_id}")
            }
            Self::NotOwned(sku) => write!(f, "equipped SKU is not owned or active: {sku}"),
            Self::ConflictingCharacterRules => f.write_str("conflicting character rules"),
        }
    }
}

impl std::error::Error for RuleError {}

#[derive(Clone, Debug, Default)]
pub struct EquipmentRuleCatalog {
    rules: BTreeMap<String, EquipmentRule>,
    slots: BTreeMap<(SlotClass, String, u8), String>,
}

impl EquipmentRuleCatalog {
    pub fn new(rules: impl IntoIterator<Item = EquipmentRule>) -> Result<Self, RuleError> {
        let mut catalog = Self::default();
        for rule in rules {
            rule.validate()?;
            if catalog.rules.contains_key(&rule.sku_id) {
                return Err(RuleError::DuplicateSku);
            }
            if catalog
                .slots
                .insert(
                    (rule.slot_class, rule.slot.clone(), rule.sub_slot),
                    rule.sku_id.clone(),
                )
                .is_some()
            {
                return Err(RuleError::DuplicateSlot);
            }
            catalog.rules.insert(rule.sku_id.clone(), rule);
        }
        Ok(catalog)
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn rule(&self, sku_id: &str) -> Option<&EquipmentRule> {
        self.rules.get(sku_id)
    }

    /// Every equippable catalog row must have one explicit rule, while rows
    /// without an equip slot (for example stackable currency grants) remain
    /// outside this profile rule table.
    pub fn validate_catalog(&self, catalog: &ShopCatalog) -> Result<(), RuleError> {
        catalog.validate().map_err(|_| RuleError::CatalogInvalid)?;
        catalog
            .items
            .iter()
            .filter_map(|item| item.equip_slot.as_deref().map(|slot| (&item.sku_id, slot)))
            .try_for_each(|(sku_id, slot)| {
                let rule = self
                    .rule(sku_id)
                    .ok_or_else(|| RuleError::MissingRule(sku_id.clone()))?;
                if rule.slot != slot {
                    return Err(RuleError::CatalogSlotMismatch {
                        sku_id: sku_id.clone(),
                    });
                }
                let expected = match catalog.item(sku_id).map(|item| item.category) {
                    Some(ShopCategory::Character) => RuleCategory::Character,
                    Some(ShopCategory::Consumable) => RuleCategory::ItemEffect,
                    Some(
                        ShopCategory::Decoration | ShopCategory::Emotion | ShopCategory::Collection,
                    )
                    | None => RuleCategory::Cosmetic,
                };
                (rule.category == expected)
                    .then_some(())
                    .ok_or(RuleError::CategoryTargetMismatch)
            })
    }

    /// Resolve a requested character and all active item effects from the
    /// server-side profile. Client supplied IDs are never trusted to override
    /// this result.
    pub fn resolve_profile<'a>(
        &self,
        requested_character: u16,
        inventory: &'a [InventoryItem],
        equipped: &'a [EquippedItem],
    ) -> Result<ResolvedProfile, RuleError> {
        let mut character = None;
        let mut effects = Vec::new();
        for equipped_item in equipped {
            let rule = self
                .rule(&equipped_item.sku_id)
                .ok_or_else(|| RuleError::UnknownEquippedSku(equipped_item.sku_id.clone()))?;
            if rule.slot != equipped_item.slot {
                return Err(RuleError::SlotMismatch {
                    sku_id: equipped_item.sku_id.clone(),
                });
            }
            if !inventory
                .iter()
                .any(|item| item.sku_id == rule.sku_id && item.active)
            {
                return Err(RuleError::NotOwned(rule.sku_id.clone()));
            }
            match rule.target {
                RuleTarget::Character {
                    base_char_id,
                    evolved_char_id,
                } if base_char_id == requested_character => {
                    if character.is_some() {
                        return Err(RuleError::ConflictingCharacterRules);
                    }
                    character = Some(ResolvedCharacter {
                        requested_character,
                        effective_character: evolved_char_id,
                        sku_id: rule.sku_id.clone(),
                        sub_slot: rule.sub_slot,
                    });
                }
                RuleTarget::ItemEffect { item_id, effect_id } => effects.push(ResolvedItemEffect {
                    sku_id: rule.sku_id.clone(),
                    item_id,
                    effect_id,
                    sub_slot: rule.sub_slot,
                }),
                RuleTarget::Character { .. } | RuleTarget::Cosmetic => {}
            }
        }
        Ok(ResolvedProfile {
            effective_character: character
                .as_ref()
                .map_or(requested_character, |item| item.effective_character),
            character,
            effects,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedCharacter {
    pub requested_character: u16,
    pub effective_character: u16,
    pub sku_id: String,
    pub sub_slot: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedItemEffect {
    pub sku_id: String,
    pub item_id: u32,
    pub effect_id: u16,
    pub sub_slot: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedProfile {
    pub effective_character: u16,
    pub character: Option<ResolvedCharacter>,
    pub effects: Vec<ResolvedItemEffect>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory(sku_id: &str, active: bool) -> InventoryItem {
        InventoryItem {
            sku_id: sku_id.into(),
            grant_kind: "permanent".into(),
            quantity: 1,
            expires_at: None,
            acquired_at: 1,
            updated_at: 1,
            active,
            equipped_slots: vec![],
        }
    }

    fn equipped(sku_id: &str, slot: &str) -> EquippedItem {
        EquippedItem {
            sku_id: sku_id.into(),
            slot: slot.into(),
            equipped_at: 2,
        }
    }

    #[test]
    fn server_resolves_owned_equipped_character_and_item_effect_separately() {
        let rules = EquipmentRuleCatalog::new([
            EquipmentRule::character_card("card.bazzi", "character", 4, 0, 3000).unwrap(),
            EquipmentRule::item_effect("item.sensor", "quick", 7, 144, 600).unwrap(),
        ])
        .unwrap();
        let resolved = rules
            .resolve_profile(
                0,
                &[
                    inventory("card.bazzi", true),
                    inventory("item.sensor", true),
                ],
                &[
                    equipped("card.bazzi", "character"),
                    equipped("item.sensor", "quick"),
                ],
            )
            .unwrap();
        assert_eq!(resolved.effective_character, 3000);
        assert_eq!(resolved.character.as_ref().unwrap().sub_slot, 4);
        assert_eq!(resolved.effects[0].item_id, 144);
        assert_eq!(resolved.effects[0].sub_slot, 7);
    }

    #[test]
    fn unequipped_or_unowned_items_cannot_change_server_resolution() {
        let rules = EquipmentRuleCatalog::new([EquipmentRule::character_card(
            "card.bazzi",
            "character",
            1,
            0,
            3000,
        )
        .unwrap()])
        .unwrap();
        assert_eq!(
            rules
                .resolve_profile(0, &[], &[equipped("card.bazzi", "character")])
                .unwrap_err(),
            RuleError::NotOwned("card.bazzi".into())
        );
        assert_eq!(
            rules
                .resolve_profile(0, &[inventory("card.bazzi", true)], &[])
                .unwrap()
                .effective_character,
            0
        );
    }

    #[test]
    fn category_slot_subslot_and_duplicate_validation_is_strict() {
        assert_eq!(
            EquipmentRule::new(
                "card.bazzi",
                RuleCategory::Character,
                SlotClass::Item,
                "quick",
                0,
                RuleTarget::Character {
                    base_char_id: 0,
                    evolved_char_id: 1
                },
            )
            .unwrap_err(),
            RuleError::CategorySlotMismatch
        );
        assert_eq!(
            EquipmentRule::character_card("card.bazzi", "character", MAX_SUB_SLOT + 1, 0, 1)
                .unwrap_err(),
            RuleError::InvalidSubSlot
        );
        assert_eq!(
            EquipmentRuleCatalog::new([
                EquipmentRule::cosmetic("hat.a", "head", 1).unwrap(),
                EquipmentRule::cosmetic("hat.b", "head", 1).unwrap(),
            ])
            .unwrap_err(),
            RuleError::DuplicateSlot
        );
    }

    #[test]
    fn every_equippable_catalog_row_requires_a_matching_rule() {
        let catalog = ShopCatalog {
            items: vec![
                crate::accounts::ShopItem {
                    sku_id: "card.bazzi".into(),
                    category: ShopCategory::Character,
                    price_lucci: 1,
                    grant: crate::accounts::ItemGrant::Permanent,
                    equip_slot: Some("character".into()),
                    enabled: true,
                },
                crate::accounts::ShopItem {
                    sku_id: "item.sensor".into(),
                    category: ShopCategory::Consumable,
                    price_lucci: 1,
                    grant: crate::accounts::ItemGrant::Stackable { max_stack: 1 },
                    equip_slot: Some("quick".into()),
                    enabled: true,
                },
                crate::accounts::ShopItem {
                    sku_id: "coin".into(),
                    category: ShopCategory::Collection,
                    price_lucci: 1,
                    grant: crate::accounts::ItemGrant::Stackable { max_stack: 1 },
                    equip_slot: None,
                    enabled: true,
                },
            ],
        };
        let rules = EquipmentRuleCatalog::new([
            EquipmentRule::character_card("card.bazzi", "character", 0, 0, 3000).unwrap(),
            EquipmentRule::item_effect("item.sensor", "quick", 0, 144, 600).unwrap(),
        ])
        .unwrap();
        rules.validate_catalog(&catalog).unwrap();
        let missing = EquipmentRuleCatalog::default();
        assert_eq!(
            missing.validate_catalog(&catalog).unwrap_err(),
            RuleError::MissingRule("card.bazzi".into())
        );
    }
}
