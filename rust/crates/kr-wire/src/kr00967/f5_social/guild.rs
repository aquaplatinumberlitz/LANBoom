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
social_record!(GuildBrowseRequest, 612, {
    requester_name: text,
    offset: u32,
    filter_public: u8,
    aux_flag: u8,
});
social_record!(GuildKeywordSearchRequest, 619, {
    requester_name: text,
    keyword: text,
    offset: u32,
});
social_record!(GuildBbsPageRequest, 613, { guild_key: u32, page: u16 });
social_record!(GuildPostAck, 472, { sub_op: u8, ok: u8 });
social_record!(GuildActionResult, 463, { action_type: u8, ok: u8, err_code: u8 });
social_record!(GuildJoinResult, 461, {
    code: u8,
    sub_flag: u8,
    guild_name: text,
    guild_key: u32,
    guild_mark: u32,
});
social_record!(GuildQuitResult, 462, { ok: u32 });
social_record!(GuildControlMembersRequest, 622, { guild_key: u32, offset: u32, limit: u32 });
social_record!(GuildApplicantsRequest, 623, {
    requester_name: text,
    guild_key: u32,
    offset: u32,
});
social_record!(GuildNoticeListRequest, 624, { requester_name: text, guild_key: u32 });
social_record!(GuildUpdateSettings, 628, {
    guild_key: u32,
    is_public: u8,
    password: text,
    minimum_level: u32,
    introduction: text,
});
social_record!(GuildSimpleCreate, 629, { local_name: text, guild_name: text });
social_record!(GuildEntryOrQuit632, 632, { guild_key: u32 });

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

/// S->C 465 (`0x10C9840`): member page for `CGuildControlMemberWnd` (`C->S 622`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildControlMemberPage(pub Vec<GuildMemberRow>);

impl GuildControlMemberPage {
    pub const OPCODE: u32 = 465;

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

/// 10-field row shared by `CFindGuildDlg` `S->C 455` (`0x10C0EE0`) and `S->C 456` (`0x10C1240`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildDirectoryRow {
    pub guild_key: u32,
    pub guild_name: String,
    pub master_name: String,
    pub is_public: u8,
    pub member_count: u16,
    pub guild_points: u32,
    pub creation_date_text: String,
    pub guild_mark: u32,
    pub minimum_level: u32,
    pub member_capacity: u16,
}

impl GuildDirectoryRow {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            guild_key: r.u32()?,
            guild_name: r.text()?,
            master_name: r.text()?,
            is_public: r.u8()?,
            member_count: r.u16()?,
            guild_points: r.u32()?,
            creation_date_text: r.text()?,
            guild_mark: r.u32()?,
            minimum_level: r.u32()?,
            member_capacity: r.u16()?,
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        w.u32(&self.guild_key)?;
        w.text(&self.guild_name)?;
        w.text(&self.master_name)?;
        w.u8(&self.is_public)?;
        w.u16(&self.member_count)?;
        w.u32(&self.guild_points)?;
        w.text(&self.creation_date_text)?;
        w.u32(&self.guild_mark)?;
        w.u32(&self.minimum_level)?;
        w.u16(&self.member_capacity)
    }
}

/// S->C 455 (`0x10C0EE0`): `TÌM HỘI` browse list with trailing `u32 total_count`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildBrowsePage {
    pub rows: Vec<GuildDirectoryRow>,
    pub total_count: u32,
}

impl GuildBrowsePage {
    pub const OPCODE: u32 = 455;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let count = r.u16()?;
        let rows = (0..count)
            .map(|_| GuildDirectoryRow::read(&mut r))
            .collect::<io::Result<Vec<_>>>()?;
        let total_count = r.u32()?;
        r.finish()?;
        Ok(Self { rows, total_count })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u16(&u16::try_from(self.rows.len()).map_err(|_| invalid())?)?;
        for row in &self.rows {
            row.write(&mut w)?;
        }
        w.u32(&self.total_count)?;
        w.finish()
    }
}

/// S->C 456 (`0x10C1240`): `TÌM HỘI` keyword search list (NO trailing `u32`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildKeywordSearchPage(pub Vec<GuildDirectoryRow>);

impl GuildKeywordSearchPage {
    pub const OPCODE: u32 = 456;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let count = r.u16()?;
        let rows = (0..count)
            .map(|_| GuildDirectoryRow::read(&mut r))
            .collect::<io::Result<Vec<_>>>()?;
        r.finish()?;
        Ok(Self(rows))
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u16(&u16::try_from(self.0.len()).map_err(|_| invalid())?)?;
        for row in &self.0 {
            row.write(&mut w)?;
        }
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildPostRow {
    pub post_id: u32,
    pub author: String,
    pub date: String,
    pub content: String,
}

impl GuildPostRow {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            post_id: r.u32()?,
            author: r.text()?,
            date: r.text()?,
            content: r.text()?,
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        w.u32(&self.post_id)?;
        w.text(&self.author)?;
        w.text(&self.date)?;
        w.text(&self.content)
    }
}

/// S->C 457 (`0x10CF280`): Guild BBS page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildBbsPage {
    pub total_posts: u32,
    pub rows: Vec<GuildPostRow>,
}

impl GuildBbsPage {
    pub const OPCODE: u32 = 457;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let total_posts = r.u32()?;
        let count = r.u16()?;
        let rows = (0..count)
            .map(|_| GuildPostRow::read(&mut r))
            .collect::<io::Result<Vec<_>>>()?;
        r.finish()?;
        Ok(Self { total_posts, rows })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u32(&self.total_posts)?;
        w.u16(&u16::try_from(self.rows.len()).map_err(|_| invalid())?)?;
        for row in &self.rows {
            row.write(&mut w)?;
        }
        w.finish()
    }
}

/// S->C 468 (`0x10D96A0`): Guild Notice list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildNoticeList(pub Vec<GuildPostRow>);

impl GuildNoticeList {
    pub const OPCODE: u32 = 468;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let count = r.u16()?;
        let rows = (0..count)
            .map(|_| GuildPostRow::read(&mut r))
            .collect::<io::Result<Vec<_>>>()?;
        r.finish()?;
        Ok(Self(rows))
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u16(&u16::try_from(self.0.len()).map_err(|_| invalid())?)?;
        for row in &self.0 {
            row.write(&mut w)?;
        }
        w.finish()
    }
}

/// C->S 614 (`0x10CFE90` / `0x10D00F0` / `0x10D3790` / `0x10D38A0`): Guild Notice & BBS write/edit/delete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuildPostCommand {
    SetNotice {
        guild_key: u32,
        content: String,
    },
    DeleteBbs {
        guild_key: u32,
        post_id: u32,
    },
    WriteBbs {
        guild_key: u32,
        title: String,
        body: String,
    },
    DeleteNotice {
        guild_key: u32,
        post_id: u32,
    },
    EditPost {
        guild_key: u32,
        post_id: u32,
        title: String,
        body: String,
    },
}

impl GuildPostCommand {
    pub const OPCODE: u32 = 614;

    pub const fn sub_op(&self) -> u8 {
        match self {
            Self::SetNotice { .. } => 0,
            Self::DeleteBbs { .. } => 1,
            Self::WriteBbs { .. } => 2,
            Self::DeleteNotice { .. } => 3,
            Self::EditPost { .. } => 4,
        }
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let cmd = match r.u8()? {
            0 => Self::SetNotice {
                guild_key: r.u32()?,
                content: r.text()?,
            },
            1 => Self::DeleteBbs {
                guild_key: r.u32()?,
                post_id: r.u32()?,
            },
            2 => Self::WriteBbs {
                guild_key: r.u32()?,
                title: r.text()?,
                body: r.text()?,
            },
            3 => Self::DeleteNotice {
                guild_key: r.u32()?,
                post_id: r.u32()?,
            },
            4 => Self::EditPost {
                guild_key: r.u32()?,
                post_id: r.u32()?,
                title: r.text()?,
                body: r.text()?,
            },
            _ => return Err(invalid()),
        };
        r.finish()?;
        Ok(cmd)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u8(&self.sub_op())?;
        match self {
            Self::SetNotice { guild_key, content } => {
                w.u32(guild_key)?;
                w.text(content)?;
            }
            Self::DeleteBbs { guild_key, post_id } | Self::DeleteNotice { guild_key, post_id } => {
                w.u32(guild_key)?;
                w.u32(post_id)?;
            }
            Self::WriteBbs {
                guild_key,
                title,
                body,
            } => {
                w.u32(guild_key)?;
                w.text(title)?;
                w.text(body)?;
            }
            Self::EditPost {
                guild_key,
                post_id,
                title,
                body,
            } => {
                w.u32(guild_key)?;
                w.u32(post_id)?;
                w.text(title)?;
                w.text(body)?;
            }
        }
        w.finish()
    }
}

/// C->S 615 (`0x10C8760` / `0x10C8900` / `0x10C9A30`): Approve/Reject/Role/Kick/Transfer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuildMemberAction {
    ApproveApplicants {
        guild_key: u32,
        applicants: Vec<String>,
    },
    RejectApplicants {
        guild_key: u32,
        applicants: Vec<String>,
    },
    RoleOrKick {
        guild_key: u32,
        member_name: String,
        role_or_kick: u16,
    },
    TransferMaster {
        guild_key: u32,
        target_name: String,
    },
}

impl GuildMemberAction {
    pub const OPCODE: u32 = 615;
    pub const ROLE_MEMBER: u16 = 0;
    pub const ROLE_OPERATOR: u16 = 1;
    pub const ROLE_SUBMASTER: u16 = 2;
    pub const ACTION_KICK: u16 = 4;

    pub const fn sub_op(&self) -> u8 {
        match self {
            Self::ApproveApplicants { .. } => 0,
            Self::RejectApplicants { .. } => 1,
            Self::RoleOrKick { .. } => 2,
            Self::TransferMaster { .. } => 3,
        }
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let action = match r.u8()? {
            0 => {
                let guild_key = r.u32()?;
                let count = r.u16()?;
                if count > 100 {
                    return Err(invalid());
                }
                let applicants = (0..count)
                    .map(|_| r.text())
                    .collect::<io::Result<Vec<_>>>()?;
                Self::ApproveApplicants {
                    guild_key,
                    applicants,
                }
            }
            1 => {
                let guild_key = r.u32()?;
                let count = r.u16()?;
                if count > 100 {
                    return Err(invalid());
                }
                let applicants = (0..count)
                    .map(|_| r.text())
                    .collect::<io::Result<Vec<_>>>()?;
                Self::RejectApplicants {
                    guild_key,
                    applicants,
                }
            }
            2 => Self::RoleOrKick {
                guild_key: r.u32()?,
                member_name: r.text()?,
                role_or_kick: r.u16()?,
            },
            3 => Self::TransferMaster {
                guild_key: r.u32()?,
                target_name: r.text()?,
            },
            _ => return Err(invalid()),
        };
        r.finish()?;
        Ok(action)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u8(&self.sub_op())?;
        match self {
            Self::ApproveApplicants {
                guild_key,
                applicants,
            }
            | Self::RejectApplicants {
                guild_key,
                applicants,
            } => {
                w.u32(guild_key)?;
                w.u16(&u16::try_from(applicants.len()).map_err(|_| invalid())?)?;
                for name in applicants {
                    w.text(name)?;
                }
            }
            Self::RoleOrKick {
                guild_key,
                member_name,
                role_or_kick,
            } => {
                w.u32(guild_key)?;
                w.text(member_name)?;
                w.u16(role_or_kick)?;
            }
            Self::TransferMaster {
                guild_key,
                target_name,
            } => {
                w.u32(guild_key)?;
                w.text(target_name)?;
            }
        }
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildApplicantRow {
    pub applicant_name: String,
    pub level: u32,
    pub apply_date: String,
    pub intro: String,
}

/// S->C 466 (`0x10C82D0`): Guild Applicant list (`ĐƠN XIN`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildApplicantList(pub Vec<GuildApplicantRow>);

impl GuildApplicantList {
    pub const OPCODE: u32 = 466;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let count = r.u16()?;
        let rows = (0..count)
            .map(|_| {
                Ok(GuildApplicantRow {
                    applicant_name: r.text()?,
                    level: r.u32()?,
                    apply_date: r.text()?,
                    intro: r.text()?,
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        r.finish()?;
        Ok(Self(rows))
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u16(&u16::try_from(self.0.len()).map_err(|_| invalid())?)?;
        for row in &self.0 {
            w.text(&row.applicant_name)?;
            w.u32(&row.level)?;
            w.text(&row.apply_date)?;
            w.text(&row.intro)?;
        }
        w.finish()
    }
}

/// S->C 475 (`0x10D99C0`): Settings Change Ack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuildSettingsAck {
    Failed,
    Updated { is_public: u8, minimum_level: u32 },
}

impl GuildSettingsAck {
    pub const OPCODE: u32 = 475;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = match r.u8()? {
            0 => Self::Failed,
            1 => Self::Updated {
                is_public: r.u8()?,
                minimum_level: r.u32()?,
            },
            _ => return Err(invalid()),
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::Failed => w.u8(&0)?,
            Self::Updated {
                is_public,
                minimum_level,
            } => {
                w.u8(&1)?;
                w.u8(is_public)?;
                w.u32(minimum_level)?;
            }
        }
        w.finish()
    }
}

/// S->C 479 (`0x10D868C`): Kicked from Guild notification (`0B`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuildKicked;

impl GuildKicked {
    pub const OPCODE: u32 = 479;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        Reader::new(body)?.finish()?;
        Ok(Self)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        Ok(Vec::new())
    }
}

/// C->S 80 (`0x13E3960`): Guild Mark change (`2B`: `u8 local_index, u8 mark` or `5B`: `u8, u32`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuildMarkRequest {
    pub local_index: u8,
    pub mark_data: u32,
}

impl GuildMarkRequest {
    pub const OPCODE: u32 = 80;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let local_index = r.u8()?;
        let mark_data = if r.0.len() == 1 {
            u32::from(r.u8()?)
        } else {
            r.u32()?
        };
        r.finish()?;
        Ok(Self {
            local_index,
            mark_data,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u8(&self.local_index)?;
        if let Ok(byte) = u8::try_from(self.mark_data) {
            w.u8(&byte)?;
        } else {
            w.u32(&self.mark_data)?;
        }
        w.finish()
    }
}

/// S->C 520 (`0x13249F0`): Guild Mark changed result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuildMarkResult {
    Updated { guild_mark: u32, local_index: u8 },
    Failed { code: std::num::NonZeroU8 },
}

impl GuildMarkResult {
    pub const OPCODE: u32 = 520;
    pub const ERR_NOT_MEMBER: u8 = 0x1e;
    pub const ERR_NOT_MASTER: u8 = 0x1f;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = match std::num::NonZeroU8::new(r.u8()?) {
            None => Self::Updated {
                guild_mark: r.u32()?,
                local_index: r.u8()?,
            },
            Some(code) => Self::Failed { code },
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::Updated {
                guild_mark,
                local_index,
            } => {
                w.u8(&0)?;
                w.u32(guild_mark)?;
                w.u8(local_index)?;
            }
            Self::Failed { code } => w.u8(&code.get())?,
        }
        w.finish()
    }
}

/// C->S 640 (`0x10C6C5F` check `u32(0), u16` / `0x6DBAF6` submit `u32(1), u16, str`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuildRenameRequest {
    Check { local_index: u16 },
    Submit { local_index: u16, new_name: String },
}

impl GuildRenameRequest {
    pub const OPCODE: u32 = 640;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = match r.u32()? {
            0 => Self::Check {
                local_index: r.u16()?,
            },
            1 => Self::Submit {
                local_index: r.u16()?,
                new_name: r.text()?,
            },
            _ => return Err(invalid()),
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::Check { local_index } => {
                w.u32(&0)?;
                w.u16(local_index)?;
            }
            Self::Submit {
                local_index,
                new_name,
            } => {
                w.u32(&1)?;
                w.u16(local_index)?;
                w.text(new_name)?;
            }
        }
        w.finish()
    }
}

/// S->C 335 (`0xD88DD0`): Guild Name change result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuildRenameResult {
    NotMaster,
    NoItem,
    Confirm { step: u16 },
    Renamed { new_name: String },
}

impl GuildRenameResult {
    pub const OPCODE: u32 = 335;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = match r.u16()? {
            0 => Self::NotMaster,
            1 => Self::NoItem,
            2 => Self::Confirm { step: r.u16()? },
            3 => Self::Renamed {
                new_name: r.text()?,
            },
            _ => return Err(invalid()),
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::NotMaster => w.u16(&0)?,
            Self::NoItem => w.u16(&1)?,
            Self::Confirm { step } => {
                w.u16(&2)?;
                w.u16(step)?;
            }
            Self::Renamed { new_name } => {
                w.u16(&3)?;
                w.text(new_name)?;
            }
        }
        w.finish()
    }
}
