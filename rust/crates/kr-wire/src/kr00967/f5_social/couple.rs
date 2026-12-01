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
