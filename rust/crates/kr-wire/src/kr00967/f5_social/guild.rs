//! Guild game packets from P465/P467. Messenger IDs use a separate transport.
use super::{Reader, Writer, invalid};
use std::io;

social_record!(GuildNameCheck, 625, { local_name: text, guild_name: text });
social_record!(GuildNameResult, 467, { reason: u32, failed: flag });
social_record!(GuildCreate, 618, {
    local_name: text, guild_name: text, password: text, reserved_empty: text,
    introduction: text, minimum_level: u32
});
social_record!(GuildOverviewRequest, 611, { local_index: u8, guild_key: u32 });
social_record!(GuildDetailRequest, 626, { local_name: text, guild_key: u32 });
social_record!(GuildDetail, 469, {
    guild_key: u32, guild_name: text, master_name: text, introduction: text,
    is_public: flag, member_total: u32, minimum_level: u16, creation_date_text: text,
    aux_a: u32, guild_grade: u16, aux_b: u32, member_capacity: u32
});
social_record!(GuildPageRequest, 621, { guild_key: u32, page_index: u32, page_size: u32 });
social_record!(GuildSearchRequest, 620, { guild_key: u32, query: text });
social_record!(GuildInviteRequest, 630, {
    local_name: text, target_name: text, guild_key: u32, local_key_160: u32
});
social_record!(GuildInviteAnswer, 633, { accepted: flag, invitee_name: text, inviter_name: text });
social_record!(GuildInviteRefused, 478, { reason: u8, name: text });
social_record!(GuildJoin, 616, { local_name: text, guild_key: u32 });
social_record!(GuildQuit, 617, { local_name: text, guild_key: u32 });
social_record!(GuildCancelJoin, 631, { local_name: text });

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildCreated {
    pub guild_name: String,
    pub guild_key: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuildCreateResult {
    Failed,
    Created {
        result: std::num::NonZeroU8,
        guild: GuildCreated,
    },
}

impl GuildCreateResult {
    pub const OPCODE: u32 = 459;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = if let Some(result) = std::num::NonZeroU8::new(r.u8()?) {
            Self::Created {
                result,
                guild: GuildCreated {
                    guild_name: r.text()?,
                    guild_key: r.u32()?,
                },
            }
        } else {
            Self::Failed
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::Failed => w.u8(&0)?,
            Self::Created { result, guild } => {
                w.u8(&result.get())?;
                w.text(&guild.guild_name)?;
                w.u32(&guild.guild_key)?;
            }
        }
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildOverviewRecord {
    pub guild_key: u32,
    pub guild_name: String,
    pub master_name: String,
    pub is_public: u8,
    pub introduction: String,
    pub member_total: u32,
    pub minimum_level: u16,
    pub creation_date_text: String,
    pub aux_a: u32,
    pub aux_flag: u8,
    pub aux_b: u16,
    pub aux_c: u32,
    pub aux_d: u32,
    pub aux_e: u32,
    pub aux_text: String,
    pub aux_f: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildOverview {
    pub header: u32,
    pub record: Option<GuildOverviewRecord>,
}

impl GuildOverview {
    pub const OPCODE: u32 = 458;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let header = r.u32()?;
        let record = if r.u8()? != 0 {
            Some(GuildOverviewRecord {
                guild_key: r.u32()?,
                guild_name: r.text()?,
                master_name: r.text()?,
                is_public: r.u8()?,
                introduction: r.text()?,
                member_total: r.u32()?,
                minimum_level: r.u16()?,
                creation_date_text: r.text()?,
                aux_a: r.u32()?,
                aux_flag: r.u8()?,
                aux_b: r.u16()?,
                aux_c: r.u32()?,
                aux_d: r.u32()?,
                aux_e: r.u32()?,
                aux_text: r.text()?,
                aux_f: r.u32()?,
            })
        } else {
            None
        };
        r.finish()?;
        Ok(Self { header, record })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u32(&self.header)?;
        w.flag(&self.record.is_some())?;
        if let Some(row) = &self.record {
            w.u32(&row.guild_key)?;
            w.text(&row.guild_name)?;
            w.text(&row.master_name)?;
            w.u8(&row.is_public)?;
            w.text(&row.introduction)?;
            w.u32(&row.member_total)?;
            w.u16(&row.minimum_level)?;
            w.text(&row.creation_date_text)?;
            w.u32(&row.aux_a)?;
            w.u8(&row.aux_flag)?;
            w.u16(&row.aux_b)?;
            w.u32(&row.aux_c)?;
            w.u32(&row.aux_d)?;
            w.u32(&row.aux_e)?;
            w.text(&row.aux_text)?;
            w.u32(&row.aux_f)?;
        }
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildMemberRow {
    pub name: String,
    pub permission: u32,
    pub aux_text: String,
    pub guild_points: u32,
    pub aux_flag: u8,
    pub last_connection_text: String,
}

impl GuildMemberRow {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            name: r.text()?,
            permission: r.u32()?,
            aux_text: r.text()?,
            guild_points: r.u32()?,
            aux_flag: r.u8()?,
            last_connection_text: r.text()?,
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        w.text(&self.name)?;
        w.u32(&self.permission)?;
        w.text(&self.aux_text)?;
        w.u32(&self.guild_points)?;
        w.u8(&self.aux_flag)?;
        w.text(&self.last_connection_text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildMemberPage(pub Vec<GuildMemberRow>);

impl GuildMemberPage {
    pub const OPCODE: u32 = 464;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let count = r.u16()?;
        let rows = read_rows(&mut r, count)?;
        r.finish()?;
        Ok(Self(rows))
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        write_rows(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildMemberSearch(pub Vec<GuildMemberRow>);

impl GuildMemberSearch {
    pub const OPCODE: u32 = 460;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let count = r.u16()?;
        if count > i16::MAX as u16 {
            return Err(invalid());
        }
        let rows = read_rows(&mut r, count)?;
        r.finish()?;
        Ok(Self(rows))
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.0.len() > i16::MAX as usize {
            return Err(invalid());
        }
        write_rows(&self.0)
    }
}

fn read_rows(r: &mut Reader<'_>, count: u16) -> io::Result<Vec<GuildMemberRow>> {
    (0..count).map(|_| GuildMemberRow::read(r)).collect()
}

fn write_rows(rows: &[GuildMemberRow]) -> io::Result<Vec<u8>> {
    let mut w = Writer::default();
    w.u16(&u16::try_from(rows.len()).map_err(|_| invalid())?)?;
    for row in rows {
        row.write(&mut w)?;
    }
    w.finish()
}
