//! Couple UI records from P467 (separate from the Couple Days event).
use super::{Reader, Writer, invalid};
use std::io;

macro_rules! with_extra {
    ($name:ident, $opcode:literal, {$($field:ident : $kind:ident),+}) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct $name {
            $(pub $field: social_type!($kind),)+
            pub extra: Option<String>,
        }

        impl $name {
            pub const OPCODE: u32 = $opcode;

            pub fn decode(body: &[u8]) -> io::Result<Self> {
                let mut r = Reader::new(body)?;
                let value = Self {
                    $($field: r.$kind()?,)+
                    extra: r.optional_text()?,
                };
                r.finish()?;
                Ok(value)
            }

            pub fn encode(&self) -> io::Result<Vec<u8>> {
                let mut w = Writer::default();
                $(w.$kind(&self.$field)?;)+
                w.optional_text(self.extra.as_deref())?;
                w.finish()
            }
        }
    };
}

with_extra!(CouplePropose, 551, { local_index: u8, ring_key: u32, target: text, message: text });
with_extra!(CoupleProposal, 280, { local_index: u8, proposer: text, message: text, ring_selector: u8 });
with_extra!(CoupleAnswer, 553, { local_index: u8, accepted: flag });
social_record!(CoupleOtherResult, 282, { local_index: u8, result: u8, text: text });
social_record!(CoupleBreakup, 559, { local_index: u8 });
social_record!(CoupleBroken, 284, { local_index: u8 });
social_record!(CoupleRingPrompt, 257, { local_index: u8, selector: u8, text_a: text, text_b: text });
social_record!(CoupleRingName, 552, { local_index: u8, selector: u8, text_a: text, ring_name: text });
social_record!(CoupleRingMemo539, 539, { local_index: u8, memo: text });
with_extra!(CoupleFreePropose550, 550, { local_index: u8, target: text, message: text });
social_record!(CoupleUpgradeRing556, 556, { local_index: u8, ring_a: u32, ring_b: u32 });
social_record!(CoupleOneTimeReq557, 557, { local_index: u8, target: text, message: text });
social_record!(CoupleOneTimeRes558, 558, { local_index: u8, accepted: flag });
social_record!(CoupleEventReq560, 560, { local_index: u8, target: text });
social_record!(CoupleEventRes561, 561, { local_index: u8, accepted: flag });
social_record!(CoupleRingUpgradeAck283, 283, { local_index: u8 });

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoupleRefresh273;

impl CoupleRefresh273 {
    pub const OPCODE: u32 = 273;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        Reader::new(body)?.finish()?;
        Ok(Self)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        Ok(Vec::new())
    }
}

/// C->S 537 (`0x108B848`): MyPage couple card query (`str target` or `u8 local_idx, str target`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoupleInfoQuery537 {
    pub local_index: u8,
    pub target: String,
}

impl CoupleInfoQuery537 {
    pub const OPCODE: u32 = 537;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        if let Ok(target) = r.text()
            && r.0.is_empty()
        {
            return Ok(Self {
                local_index: 0,
                target,
            });
        }
        let mut r = Reader::new(body)?;
        let value = Self {
            local_index: r.u8()?,
            target: r.text()?,
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u8(&self.local_index)?;
        w.text(&self.target)?;
        w.finish()
    }
}

/// C->S 540 (`0x108B8A6` / divorce): accepts either `1B` `local_index` or `str target`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoupleSubAction540 {
    Breakup { local_index: u8 },
    TargetQuery { target: String },
}

impl CoupleSubAction540 {
    pub const OPCODE: u32 = 540;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() == 1 {
            let mut r = Reader::new(body)?;
            let local_index = r.u8()?;
            r.finish()?;
            return Ok(Self::Breakup { local_index });
        }
        let mut r = Reader::new(body)?;
        let target = r.text()?;
        r.finish()?;
        Ok(Self::TargetQuery { target })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::Breakup { local_index } => w.u8(local_index)?,
            Self::TargetQuery { target } => w.text(target)?,
        }
        w.finish()
    }
}

/// C->S 554 (`0x128D73D` LeaveCouple `1B` OR Anniversary date `5B`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoupleAction554 {
    Breakup {
        local_index: u8,
    },
    Anniversary {
        local_index: u8,
        year: u16,
        month: u8,
        day: u8,
    },
}

impl CoupleAction554 {
    pub const OPCODE: u32 = 554;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let local_index = r.u8()?;
        if r.0.is_empty() {
            return Ok(Self::Breakup { local_index });
        }
        let value = Self::Anniversary {
            local_index,
            year: r.u16()?,
            month: r.u8()?,
            day: r.u8()?,
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::Breakup { local_index } => w.u8(local_index)?,
            Self::Anniversary {
                local_index,
                year,
                month,
                day,
            } => {
                w.u8(local_index)?;
                w.u16(year)?;
                w.u8(month)?;
                w.u8(day)?;
            }
        }
        w.finish()
    }
}

/// C->S 519 (`0x128D2A9`) auto-sent after `S->C 284` breakup (`u8 local_idx, u8(7), u32(0), str ""[, u8, u8]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CouplePostBreakup519 {
    pub local_index: u8,
    pub kind: u8,
    pub item_id: u32,
    pub text: String,
    pub tail_flags: Option<(u8, u8)>,
}

impl CouplePostBreakup519 {
    pub const OPCODE: u32 = 519;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let local_index = r.u8()?;
        let kind = r.u8()?;
        let item_id = r.u32()?;
        let text = r.text()?;
        let tail_flags = if r.0.is_empty() {
            None
        } else {
            Some((r.u8()?, r.u8()?))
        };
        r.finish()?;
        Ok(Self {
            local_index,
            kind,
            item_id,
            text,
            tail_flags,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u8(&self.local_index)?;
        w.u8(&self.kind)?;
        w.u32(&self.item_id)?;
        w.text(&self.text)?;
        if let Some((a, b)) = self.tail_flags {
            w.u8(&a)?;
            w.u8(&b)?;
        }
        w.finish()
    }
}

/// C->S 670 (`CoupleDays` @ `0x583530` / `0x583E80` / `0xD02910`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoupleDaysRequest670 {
    SubAction { local_index: u8, sub_action: u8 },
    StreamAction { action: u32, payload: Vec<u8> },
}

impl CoupleDaysRequest670 {
    pub const OPCODE: u32 = 670;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() == 2 {
            let mut r = Reader::new(body)?;
            let value = Self::SubAction {
                local_index: r.u8()?,
                sub_action: r.u8()?,
            };
            r.finish()?;
            return Ok(value);
        }
        let mut r = Reader::new(body)?;
        let action = r.u32()?;
        let rest = r.take(r.0.len())?.to_vec();
        r.finish()?;
        Ok(Self::StreamAction {
            action,
            payload: rest,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::SubAction {
                local_index,
                sub_action,
            } => {
                w.u8(local_index)?;
                w.u8(sub_action)?;
            }
            Self::StreamAction { action, payload } => {
                w.u32(action)?;
                w.extend(payload)?;
            }
        }
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoupleResult {
    pub local_index: u8,
    pub result: u8,
    pub partner: String,
    pub message: String,
    pub grade: Option<u8>,
}

impl CoupleResult {
    pub const OPCODE: u32 = 281;
    pub const PAIRED: u8 = 0x11;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let local_index = r.u8()?;
        let result = r.u8()?;
        let value = Self {
            local_index,
            result,
            partner: r.text()?,
            message: r.text()?,
            grade: (result == Self::PAIRED).then(|| r.u8()).transpose()?,
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if (self.result == Self::PAIRED) != self.grade.is_some() {
            return Err(invalid());
        }
        let mut w = Writer::default();
        w.u8(&self.local_index)?;
        w.u8(&self.result)?;
        w.text(&self.partner)?;
        w.text(&self.message)?;
        if let Some(grade) = self.grade {
            w.u8(&grade)?;
        }
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoupleStatusRecord {
    pub state: u8,
    pub partner: Option<(u8, String)>,
    pub notice: u16,
    pub notice_text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoupleStatus(pub Vec<CoupleStatusRecord>);

impl CoupleStatus {
    pub const OPCODE: u32 = 279;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let count = r.u8()?;
        let mut rows = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let state = r.u8()?;
            let partner = if state == 0 {
                None
            } else {
                Some((r.u8()?, r.text()?))
            };
            let notice = r.u16()?;
            let notice_text = (notice != 0).then(|| r.text()).transpose()?;
            rows.push(CoupleStatusRecord {
                state,
                partner,
                notice,
                notice_text,
            });
        }
        r.finish()?;
        Ok(Self(rows))
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u8(&u8::try_from(self.0.len()).map_err(|_| invalid())?)?;
        for row in &self.0 {
            if (row.state != 0) != row.partner.is_some()
                || (row.notice != 0) != row.notice_text.is_some()
            {
                return Err(invalid());
            }
            w.u8(&row.state)?;
            if let Some((grade, ref partner)) = row.partner {
                w.u8(&grade)?;
                w.text(partner)?;
            }
            w.u16(&row.notice)?;
            if let Some(text) = &row.notice_text {
                w.text(text)?;
            }
        }
        w.finish()
    }
}
