// Event-family codecs kept as a child module of `f6_events` to preserve its public API.
use super::*;

/// F6-10 Exchange (`CExchangeStage`, Stage 16): `C->S 111`, `S->C 143, 144, 145, 147`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExchangeOfferItemWire {
    pub sys_item_id: u32,
    pub expire_systemtime: [u8; 16],
    pub qty: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExchangeOfferWire {
    pub lucci: u32,
    pub items: Vec<ExchangeOfferItemWire>,
}

impl ExchangeOfferWire {
    fn read_from(r: &mut Reader<'_>) -> io::Result<Self> {
        let lucci = r.u32()?;
        let count = usize::from(r.u8()?);
        let items = r.list(count, 21, |r| {
            let sys_item_id = r.u32()?;
            let raw = super::super::decode_bytes(r.take(16)?)?;
            let expire_systemtime: [u8; 16] = raw.try_into().map_err(|_| bad_seasonal_body())?;
            let qty = r.u8()?;
            Ok(ExchangeOfferItemWire {
                sys_item_id,
                expire_systemtime,
                qty,
            })
        })?;
        Ok(Self { lucci, items })
    }

    fn write_to(&self, out: &mut Writer) -> io::Result<()> {
        out.u32(self.lucci)?;
        out.count8(self.items.len())?;
        for item in &self.items {
            out.u32(item.sys_item_id)?;
            let enc = super::super::encode_bytes(&item.expire_systemtime)?;
            out.check_capacity(enc.len())?;
            out.0.extend_from_slice(&enc);
            out.u8(item.qty)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExchangeAction111 {
    Unlock,
    LockOffer(ExchangeOfferWire),
    Execute,
    Other(u8),
}

impl ExchangeAction111 {
    pub const OPCODE: u32 = 111;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let action = r.u8()?;
        let res = match action {
            2 => Self::Unlock,
            3 => Self::LockOffer(ExchangeOfferWire::read_from(&mut r)?),
            5 => Self::Execute,
            other => Self::Other(other),
        };
        r.finish()?;
        Ok(res)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::Unlock => out.u8(2)?,
            Self::LockOffer(offer) => {
                out.u8(3)?;
                offer.write_to(&mut out)?;
            }
            Self::Execute => out.u8(5)?,
            Self::Other(code) => out.u8(*code)?,
        }
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExchangeEvent144 {
    None,
    Unlocked(Vec<u8>),
    PartnerReady(Vec<u8>),
    WaitToConfirm,
    Canceled(Vec<u8>),
    Reset(Vec<u8>),
    ExchangePressed(Vec<u8>),
    WaitExchange,
    TradeComplete(ExchangeOfferWire, ExchangeOfferWire),
    Leaved,
    Joined,
    ResetOnError,
    AlreadyHave,
    IllegalLucci,
    FullOfBag,
}

impl ExchangeEvent144 {
    fn write_to(&self, out: &mut Writer) -> io::Result<()> {
        match self {
            Self::None => out.u8(0)?,
            Self::Unlocked(name) => {
                out.u8(1)?;
                out.string(name)?;
            }
            Self::PartnerReady(name) => {
                out.u8(4)?;
                out.string(name)?;
            }
            Self::WaitToConfirm => out.u8(5)?,
            Self::Canceled(name) => {
                out.u8(6)?;
                out.string(name)?;
            }
            Self::Reset(name) => {
                out.u8(7)?;
                out.string(name)?;
            }
            Self::ExchangePressed(name) => {
                out.u8(8)?;
                out.string(name)?;
            }
            Self::WaitExchange => out.u8(9)?,
            Self::TradeComplete(seat0_recv, seat1_recv) => {
                out.u8(10)?;
                seat0_recv.write_to(out)?;
                seat1_recv.write_to(out)?;
            }
            Self::Leaved => out.u8(11)?,
            Self::Joined => out.u8(12)?,
            Self::ResetOnError => out.u8(13)?,
            Self::AlreadyHave => out.u8(16)?,
            Self::IllegalLucci => out.u8(17)?,
            Self::FullOfBag => out.u8(18)?,
        }
        Ok(())
    }
}

pub fn encode_exchange_state_143(state: u8, event: &ExchangeEvent144) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(state)?;
    event.write_to(&mut out)?;
    Ok(out.0)
}

pub fn encode_exchange_event_144(event: &ExchangeEvent144) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    event.write_to(&mut out)?;
    Ok(out.0)
}

pub fn encode_exchange_offer_145(seat: u8, offer: &ExchangeOfferWire) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(seat)?;
    offer.write_to(&mut out)?;
    Ok(out.0)
}

pub fn encode_exchange_ssn_147(ok: u8) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(ok)?;
    Ok(out.0)
}

/// Decodes `CExchangeLobbyStrategy::SendCreateRoom` (`C->S 81` @ `0x00DAF2E0`):
/// `u8 room_type, str title, u32 char0, u32 char1, str password, u8 flag`
/// Verified against `sub_DAE9B0` + `sub_DAEFB0`:
/// - `room_type == 0`: `Phòng trao đổi` (2-seat Exchange, Stage 16 `CExchangeStage`, no password)
/// - `room_type == 1`: `Phòng chat` (12-seat ChatRoom, Stage 17 `CChatRoomStage`, optional password)
///
/// Rewrites into a standard `create81` body with `team_selector = 1` for Exchange rooms so
/// `S->C 86`/`87` flip `byte[0] = 1` (entering Stage 16 `CExchangeStage`).
pub fn rewrite_exchange_create81(body: &[u8]) -> io::Result<Option<(Vec<u8>, bool)>> {
    let mut r = Reader::new(body)?;
    let Ok(room_type) = r.u8() else {
        return Ok(None);
    };
    let is_exchange = room_type == 0;
    let Ok(title) = r.string() else {
        return Ok(None);
    };
    let Ok(_char0) = r.u32() else {
        return Ok(None);
    };
    let Ok(_char1) = r.u32() else {
        return Ok(None);
    };
    let Ok(password) = r.string() else {
        return Ok(None);
    };
    let Ok(_flag) = r.u8() else {
        return Ok(None);
    };
    if r.finish().is_err() {
        return Ok(None);
    }
    let out_title = if title.is_empty() {
        b"Exchange".as_slice()
    } else {
        title.as_slice()
    };
    let mut out = Writer::default();
    out.string(out_title)?;
    out.string(&password)?;
    out.u32(0)?; // room_mode = 0
    out.u32(if is_exchange { 1 } else { 0 })?; // team_selector = 1 -> S->C 86/87 byte0=1 -> Stage 16!
    for _ in 0..10 {
        out.u32(0)?;
    }
    for _ in 0..4 {
        out.u8(0)?;
    }
    Ok(Some((out.0, is_exchange)))
}
