#![deny(unsafe_code)]

//! Phase B1 gates for the KR00967 shop catalog and Lucci transactions.
//!
//! The client evidence identifies the wire fields and client-side checks, but
//! does not prove server acceptance.  These helpers therefore fail closed:
//! unknown catalog records, currencies, intent values, and malformed requests
//! are rejected before a caller constructs a packet.

use crate::accounts;
use std::collections::{BTreeMap, BTreeSet};

pub const CATALOG_INIT_VA: u32 = 0x11E2620;
pub const LUCCI_CHECK_VA: u32 = 0x11A95F0;
pub const S2C20_INTENT: u8 = 14;
pub const BUY_535_OPCODE: u16 = 535;
pub const GIFT_524_OPCODE: u16 = 524;
pub const LUCCI_135_OPCODE: u16 = 135;
pub const MAX_QUANTITY: u32 = 999_999;
pub const MAX_LINES_535: usize = 3;
pub const MAX_SKU_LEN: usize = 128;
pub const MAX_NAME_LEN: usize = 256;
pub const MAX_RECIPIENT_LEN: usize = 64;
pub const MAX_MESSAGE_LEN: usize = 256;
pub const MAX_REQUEST_ID_LEN: usize = 128;
pub const MAX_PRICE: u64 = u32::MAX as u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Currency {
    Cash = 0,
    Lucci = 1,
    Gcoupon = 2,
    Capoint = 5,
}

impl TryFrom<u8> for Currency {
    type Error = ShopGateError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Cash),
            1 => Ok(Self::Lucci),
            2 => Ok(Self::Gcoupon),
            5 => Ok(Self::Capoint),
            _ => Err(ShopGateError::UnsupportedCurrency),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShopGateError {
    InvalidInput,
    UnknownSku,
    DisabledItem,
    DuplicateCatalogSku,
    UnsupportedCurrency,
    InvalidIntent,
    InsufficientLucci,
    QuantityOutOfRange,
    PriceOutOfRange,
    PriceMismatch,
    InvalidRecipient,
    SelfGift,
    InvalidRequestId,
    DuplicateRequest,
    InvalidWireValue,
}

impl std::fmt::Display for ShopGateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ShopGateError {}

impl From<ShopGateError> for accounts::Error {
    fn from(error: ShopGateError) -> Self {
        match error {
            ShopGateError::InsufficientLucci => Self::InsufficientFunds,
            ShopGateError::DuplicateRequest => Self::Conflict,
            ShopGateError::InvalidInput
            | ShopGateError::UnknownSku
            | ShopGateError::DisabledItem
            | ShopGateError::DuplicateCatalogSku
            | ShopGateError::UnsupportedCurrency
            | ShopGateError::InvalidIntent
            | ShopGateError::QuantityOutOfRange
            | ShopGateError::PriceOutOfRange
            | ShopGateError::PriceMismatch
            | ShopGateError::InvalidRecipient
            | ShopGateError::SelfGift
            | ShopGateError::InvalidRequestId
            | ShopGateError::InvalidWireValue => Self::InvalidInput,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    pub sku: String,
    pub item_key: u32,
    pub enabled: bool,
    pub currency: Currency,
    pub quantity: u32,
    pub period_days: u32,
    pub price: u64,
    pub reference_price: u64,
    pub metadata: u32,
    pub name: String,
}

impl CatalogEntry {
    pub fn validate(&self) -> Result<(), ShopGateError> {
        validate_sku(&self.sku)?;
        if self.item_key == 0 || !self.enabled {
            return Err(if self.enabled {
                ShopGateError::InvalidInput
            } else {
                ShopGateError::DisabledItem
            });
        }
        if self.quantity == 0 || self.quantity > MAX_QUANTITY {
            return Err(ShopGateError::QuantityOutOfRange);
        }
        if self.price > MAX_PRICE || self.reference_price > MAX_PRICE {
            return Err(ShopGateError::PriceOutOfRange);
        }
        validate_name(&self.name)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShopCatalog {
    entries: BTreeMap<String, CatalogEntry>,
}

impl ShopCatalog {
    pub fn new(entries: impl IntoIterator<Item = CatalogEntry>) -> Result<Self, ShopGateError> {
        let mut catalog = Self::default();
        for entry in entries {
            entry.validate()?;
            if catalog.entries.insert(entry.sku.clone(), entry).is_some() {
                return Err(ShopGateError::DuplicateCatalogSku);
            }
        }
        Ok(catalog)
    }

    pub fn lookup(&self, sku: &str) -> Result<&CatalogEntry, ShopGateError> {
        validate_sku(sku)?;
        let entry = self.entries.get(sku).ok_or(ShopGateError::UnknownSku)?;
        if !entry.enabled {
            return Err(ShopGateError::DisabledItem);
        }
        Ok(entry)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct S2c20Response {
    pub slot: u8,
    pub value_a: u8,
    pub value_b: u32,
    pub remain_lucci: u32,
    pub value_d: u32,
    pub value_e: u32,
    pub intent: u8,
}

impl S2c20Response {
    pub fn validate(&self) -> Result<(), ShopGateError> {
        validate_s2c20_intent(self.intent)?;
        Ok(())
    }
}

pub fn validate_s2c20_intent(intent: u8) -> Result<(), ShopGateError> {
    (intent == S2C20_INTENT)
        .then_some(())
        .ok_or(ShopGateError::InvalidIntent)
}

pub fn build_s2c20_response(
    slot: u8,
    value_a: u8,
    value_b: u32,
    remain_lucci: u32,
    value_d: u32,
    value_e: u32,
) -> Result<S2c20Response, ShopGateError> {
    let response = S2c20Response {
        slot,
        value_a,
        value_b,
        remain_lucci,
        value_d,
        value_e,
        intent: S2C20_INTENT,
    };
    response.validate()?;
    Ok(response)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LucciCharge {
    pub price: u64,
    pub quantity: u32,
    pub total: u64,
    pub before: u64,
    pub after: u64,
    pub delta: i64,
}

pub fn check_lucci(balance: u64, price: u64, quantity: u32) -> Result<LucciCharge, ShopGateError> {
    if balance > u64::from(u32::MAX) {
        return Err(ShopGateError::InvalidWireValue);
    }
    if quantity == 0 || quantity > MAX_QUANTITY {
        return Err(ShopGateError::QuantityOutOfRange);
    }
    if price > MAX_PRICE {
        return Err(ShopGateError::PriceOutOfRange);
    }
    let total = price
        .checked_mul(u64::from(quantity))
        .ok_or(ShopGateError::PriceOutOfRange)?;
    let after = balance
        .checked_sub(total)
        .ok_or(ShopGateError::InsufficientLucci)?;
    let delta = i64::try_from(total)
        .map_err(|_| ShopGateError::PriceOutOfRange)?
        .checked_neg()
        .ok_or(ShopGateError::PriceOutOfRange)?;
    Ok(LucciCharge {
        price,
        quantity,
        total,
        before: balance,
        after,
        delta,
    })
}

pub fn calculate_lucci_delta(before: u64, after: u64) -> Result<i64, ShopGateError> {
    if after > u64::from(u32::MAX) || before > u64::from(u32::MAX) {
        return Err(ShopGateError::InvalidWireValue);
    }
    let difference = i128::from(after) - i128::from(before);
    i64::try_from(difference).map_err(|_| ShopGateError::InvalidWireValue)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lucci135 {
    pub local_index: u8,
    pub remain_lucci: u32,
}

pub fn build_lucci_135(local_index: u8, remain_lucci: u64) -> Result<Lucci135, ShopGateError> {
    let remain_lucci = u32::try_from(remain_lucci).map_err(|_| ShopGateError::InvalidWireValue)?;
    Ok(Lucci135 {
        local_index,
        remain_lucci,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buy535Line {
    pub sku: String,
    pub item_key: u32,
    pub quantity: u32,
    pub period_days: u32,
    pub price: u64,
    pub currency: Currency,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buy535Request {
    pub request_id: String,
    pub stage_context: u32,
    pub lines: Vec<Buy535Line>,
}

pub fn validate_buy_535(
    catalog: &ShopCatalog,
    request: &Buy535Request,
    lucci_balance: u64,
) -> Result<Option<LucciCharge>, ShopGateError> {
    validate_request_id(&request.request_id)?;
    if request.lines.is_empty() || request.lines.len() > MAX_LINES_535 {
        return Err(ShopGateError::QuantityOutOfRange);
    }
    let mut lucci_total = 0_u64;
    let mut lucci_quantity = 0_u32;
    let mut lucci_price = 0_u64;
    for line in &request.lines {
        let entry = catalog.lookup(&line.sku)?;
        if line.item_key != entry.item_key
            || line.period_days != entry.period_days
            || line.price != entry.price
            || line.currency != entry.currency
        {
            return Err(ShopGateError::PriceMismatch);
        }
        if line.quantity == 0 || line.quantity > MAX_QUANTITY {
            return Err(ShopGateError::QuantityOutOfRange);
        }
        if line.currency == Currency::Lucci {
            let line_total = line
                .price
                .checked_mul(u64::from(line.quantity))
                .ok_or(ShopGateError::PriceOutOfRange)?;
            lucci_total = lucci_total
                .checked_add(line_total)
                .ok_or(ShopGateError::PriceOutOfRange)?;
            if lucci_quantity == 0 {
                lucci_price = line.price;
            }
            lucci_quantity = lucci_quantity
                .checked_add(line.quantity)
                .ok_or(ShopGateError::QuantityOutOfRange)?;
        }
    }
    if lucci_total == 0 {
        return Ok(None);
    }
    let after = lucci_balance
        .checked_sub(lucci_total)
        .ok_or(ShopGateError::InsufficientLucci)?;
    let delta = calculate_lucci_delta(lucci_balance, after)?;
    Ok(Some(LucciCharge {
        price: lucci_price,
        quantity: lucci_quantity,
        total: lucci_total,
        before: lucci_balance,
        after,
        delta,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gift524Request {
    pub request_id: String,
    pub sku: String,
    pub item_key: u32,
    pub recipient: String,
    pub message: String,
    pub quantity: u32,
}

pub fn validate_gift_524(
    catalog: &ShopCatalog,
    request: &Gift524Request,
    sender_player: &str,
    lucci_balance: u64,
) -> Result<Option<LucciCharge>, ShopGateError> {
    validate_request_id(&request.request_id)?;
    let entry = catalog.lookup(&request.sku)?;
    if request.item_key != entry.item_key {
        return Err(ShopGateError::PriceMismatch);
    }
    if request.quantity == 0 || request.quantity > MAX_QUANTITY {
        return Err(ShopGateError::QuantityOutOfRange);
    }
    validate_recipient(&request.recipient)?;
    validate_name(sender_player)?;
    if request.recipient == sender_player {
        return Err(ShopGateError::SelfGift);
    }
    if request.message.len() > MAX_MESSAGE_LEN || request.message.chars().any(char::is_control) {
        return Err(ShopGateError::InvalidInput);
    }
    if entry.currency == Currency::Lucci {
        Ok(Some(check_lucci(
            lucci_balance,
            entry.price,
            request.quantity,
        )?))
    } else {
        Ok(None)
    }
}

/// Transaction boundary that makes the buy/gift request ID part of the gate.
/// Validation happens before the ID is reserved, so a malformed request does
/// not consume a retry token; a successfully validated ID can never be reused.
#[derive(Debug, Default, Clone)]
pub struct ShopTransactionGate {
    idempotency: IdempotencyLedger,
}

impl ShopTransactionGate {
    pub fn validate_buy_535(
        &mut self,
        catalog: &ShopCatalog,
        request: &Buy535Request,
        lucci_balance: u64,
    ) -> Result<Option<LucciCharge>, ShopGateError> {
        let charge = validate_buy_535(catalog, request, lucci_balance)?;
        self.idempotency.record_buy(&request.request_id)?;
        Ok(charge)
    }

    pub fn validate_gift_524(
        &mut self,
        catalog: &ShopCatalog,
        request: &Gift524Request,
        sender_player: &str,
        lucci_balance: u64,
    ) -> Result<Option<LucciCharge>, ShopGateError> {
        let charge = validate_gift_524(catalog, request, sender_player, lucci_balance)?;
        self.idempotency.record_gift(&request.request_id)?;
        Ok(charge)
    }

    pub fn is_reserved(&self, opcode: u16, request_id: &str) -> bool {
        self.idempotency.contains(&format!("{opcode}:{request_id}"))
    }
}

#[derive(Debug, Default, Clone)]
pub struct IdempotencyLedger {
    seen: BTreeSet<String>,
}

impl IdempotencyLedger {
    pub fn record(&mut self, request_id: &str) -> Result<(), ShopGateError> {
        validate_request_id(request_id)?;
        if !self.seen.insert(request_id.to_owned()) {
            return Err(ShopGateError::DuplicateRequest);
        }
        Ok(())
    }

    pub fn record_buy(&mut self, request_id: &str) -> Result<(), ShopGateError> {
        self.record_scoped(BUY_535_OPCODE, request_id)
    }

    pub fn record_gift(&mut self, request_id: &str) -> Result<(), ShopGateError> {
        self.record_scoped(GIFT_524_OPCODE, request_id)
    }

    pub fn contains(&self, request_id: &str) -> bool {
        self.seen.contains(request_id)
    }

    fn record_scoped(&mut self, opcode: u16, request_id: &str) -> Result<(), ShopGateError> {
        validate_request_id(request_id)?;
        if !self.seen.insert(format!("{opcode}:{request_id}")) {
            return Err(ShopGateError::DuplicateRequest);
        }
        Ok(())
    }
}

pub fn validate_request_id(request_id: &str) -> Result<(), ShopGateError> {
    if !(1..=MAX_REQUEST_ID_LEN).contains(&request_id.len())
        || request_id.chars().any(char::is_control)
    {
        return Err(ShopGateError::InvalidRequestId);
    }
    Ok(())
}

fn validate_sku(sku: &str) -> Result<(), ShopGateError> {
    if !(1..=MAX_SKU_LEN).contains(&sku.len())
        || sku.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(ShopGateError::InvalidInput);
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<(), ShopGateError> {
    if !(1..=MAX_NAME_LEN).contains(&name.len()) || name.chars().any(char::is_control) {
        return Err(ShopGateError::InvalidInput);
    }
    Ok(())
}

fn validate_recipient(recipient: &str) -> Result<(), ShopGateError> {
    if !(1..=MAX_RECIPIENT_LEN).contains(&recipient.len())
        || recipient
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(ShopGateError::InvalidRecipient);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lucci_entry() -> CatalogEntry {
        CatalogEntry {
            sku: "lucci-sku".to_owned(),
            item_key: 7,
            enabled: true,
            currency: Currency::Lucci,
            quantity: 1,
            period_days: 30,
            price: 25,
            reference_price: 25,
            metadata: 0,
            name: "Lucci item".to_owned(),
        }
    }

    fn catalog() -> ShopCatalog {
        ShopCatalog::new([lucci_entry()]).expect("valid fixture")
    }

    #[test]
    fn catalog_lookup_is_fail_closed() {
        let catalog = catalog();
        assert_eq!(catalog.lookup("missing"), Err(ShopGateError::UnknownSku));
        assert_eq!(catalog.lookup("bad sku"), Err(ShopGateError::InvalidInput));
    }

    #[test]
    fn catalog_rejects_duplicates_and_disabled_items() {
        let mut disabled = lucci_entry();
        disabled.enabled = false;
        assert_eq!(
            ShopCatalog::new([disabled]),
            Err(ShopGateError::DisabledItem)
        );
        let entry = lucci_entry();
        assert_eq!(
            ShopCatalog::new([entry.clone(), entry]),
            Err(ShopGateError::DuplicateCatalogSku)
        );
    }

    #[test]
    fn intent_and_wire_metadata_are_fixed() {
        assert_eq!(validate_s2c20_intent(13), Err(ShopGateError::InvalidIntent));
        let response = build_s2c20_response(2, 1, 3, 4, 5, 6).expect("intent 14");
        assert_eq!(response.intent, S2C20_INTENT);
        assert_eq!(
            build_lucci_135(2, u64::from(u32::MAX) + 1),
            Err(ShopGateError::InvalidWireValue)
        );
    }

    #[test]
    fn lucci_check_is_checked_and_reports_negative_delta() {
        let charge = check_lucci(100, 25, 2).expect("funded");
        assert_eq!(charge.after, 50);
        assert_eq!(charge.delta, -50);
        assert_eq!(
            check_lucci(49, 25, 2),
            Err(ShopGateError::InsufficientLucci)
        );
        assert_eq!(calculate_lucci_delta(100, 50), Ok(-50));
        assert_eq!(calculate_lucci_delta(50, 100), Ok(50));
    }

    #[test]
    fn buy_validates_catalog_values_and_lucci() {
        let request = Buy535Request {
            request_id: "buy-1".to_owned(),
            stage_context: 9,
            lines: vec![Buy535Line {
                sku: "lucci-sku".to_owned(),
                item_key: 7,
                quantity: 2,
                period_days: 30,
                price: 25,
                currency: Currency::Lucci,
            }],
        };
        let charge = validate_buy_535(&catalog(), &request, 100)
            .expect("valid buy")
            .expect("lucci charge");
        assert_eq!(charge.total, 50);
        let mut mismatch = request.clone();
        mismatch.lines[0].price = 26;
        assert_eq!(
            validate_buy_535(&catalog(), &mismatch, 100),
            Err(ShopGateError::PriceMismatch)
        );

        let mut gate = ShopTransactionGate::default();
        assert!(
            gate.validate_buy_535(&catalog(), &request, 100)
                .expect("first request")
                .is_some()
        );
        assert_eq!(
            gate.validate_buy_535(&catalog(), &request, 100),
            Err(ShopGateError::DuplicateRequest)
        );
        assert!(gate.is_reserved(BUY_535_OPCODE, "buy-1"));
    }

    #[test]
    fn gift_rejects_self_and_invalid_recipient() {
        let request = Gift524Request {
            request_id: "gift-1".to_owned(),
            sku: "lucci-sku".to_owned(),
            item_key: 7,
            recipient: "alice".to_owned(),
            message: "hello".to_owned(),
            quantity: 1,
        };
        assert_eq!(
            validate_gift_524(&catalog(), &request, "alice", 100),
            Err(ShopGateError::SelfGift)
        );
        let mut malformed = request;
        malformed.recipient = "bad name".to_owned();
        assert_eq!(
            validate_gift_524(&catalog(), &malformed, "sender", 100),
            Err(ShopGateError::InvalidRecipient)
        );
    }

    #[test]
    fn idempotency_rejects_replays_for_buy_and_gift_keys() {
        let mut ledger = IdempotencyLedger::default();
        assert_eq!(ledger.record("535:buy-1"), Ok(()));
        assert_eq!(
            ledger.record("535:buy-1"),
            Err(ShopGateError::DuplicateRequest)
        );
        assert!(ledger.contains("535:buy-1"));
        assert_eq!(ledger.record(""), Err(ShopGateError::InvalidRequestId));

        let mut scoped = IdempotencyLedger::default();
        assert_eq!(scoped.record_buy("same-id"), Ok(()));
        assert_eq!(scoped.record_gift("same-id"), Ok(()));
        assert_eq!(
            scoped.record_buy("same-id"),
            Err(ShopGateError::DuplicateRequest)
        );
    }
}
