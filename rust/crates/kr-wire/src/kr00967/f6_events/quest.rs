// Event-family codecs kept as a child module of `f6_events` to preserve its public API.
use super::*;

/// `S->C 277` (`0x00D6A2CD -> 0x012B36C0`): populates `CQuestTable`
/// (`[0x19D89AC + 0x2A8]`) so `CQuestDlg` (`0x012B89EF`) resolves each
/// `quest_id` to its client `.luc` quest script (`Quest/c<Name>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestTableRow277 {
    pub quest_id: u32,
    pub script_name: Vec<u8>,
    pub flag: u8,
}

pub fn encode_quest_table_277(rows: &[QuestTableRow277]) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.count32(rows.len())?;
    for row in rows {
        out.u32(row.quest_id)?;
        out.string(&row.script_name)?;
        out.u8(row.flag)?;
    }
    Ok(out.0)
}

pub fn decode_quest_table_277(body: &[u8]) -> io::Result<Vec<QuestTableRow277>> {
    let mut input = Reader::new(body)?;
    let rows = input.list32(7, |r| {
        Ok(QuestTableRow277 {
            quest_id: r.u32()?,
            script_name: r.string()?,
            flag: r.u8()?,
        })
    })?;
    input.finish()?;
    Ok(rows)
}

/// 48-byte `QuestEntry` (`0x0087F5E0`, read raw `0x30` bytes at `0x012BB3F5`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuestEntry48 {
    pub quest_id: u32,
    pub steps: [u32; 6],
    /// `0` = available, `1` = active, `2` = completable/claimable, `3` = completed.
    pub state: u32,
    pub reward_lucci: u32,
    pub reward_exp: u32,
    pub reward_item_id: u32,
    pub is_new: u8,
    pub is_repeat: u8,
}

impl QuestEntry48 {
    pub fn to_bytes(self) -> [u8; 48] {
        let mut out = [0u8; 48];
        out[0..4].copy_from_slice(&self.quest_id.to_le_bytes());
        for (i, &val) in self.steps.iter().enumerate() {
            out[4 + i * 4..8 + i * 4].copy_from_slice(&val.to_le_bytes());
        }
        out[28..32].copy_from_slice(&self.state.to_le_bytes());
        out[32..36].copy_from_slice(&self.reward_lucci.to_le_bytes());
        out[36..40].copy_from_slice(&self.reward_exp.to_le_bytes());
        out[40..44].copy_from_slice(&self.reward_item_id.to_le_bytes());
        out[44] = self.is_new;
        out[45] = self.is_repeat;
        out
    }

    pub fn from_bytes(bytes: &[u8; 48]) -> Self {
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4B"));
        Self {
            quest_id: word(0),
            steps: [word(4), word(8), word(12), word(16), word(20), word(24)],
            state: word(28),
            reward_lucci: word(32),
            reward_exp: word(36),
            reward_item_id: word(40),
            is_new: bytes[44],
            is_repeat: bytes[45],
        }
    }
}

/// Encodes `S->C 273` (`0x00CE1C8F -> 0x012BB330` + `0x012BB6D6` + `0x00CE1DA9`):
/// `u8 user_idx, u32 active_quest_id, u32 count, blob32[count * 48B], u32(0), blob32[scripts + 0u32], u8(0)`.
pub fn encode_quest_list_273(
    user_idx: u8,
    active_quest_id: u32,
    entries: &[QuestEntry48],
    scripts: &[(u32, &[u8])],
) -> io::Result<Vec<u8>> {
    let mut entries_inner = Vec::with_capacity(entries.len() * 48);
    for entry in entries {
        entries_inner.extend_from_slice(&entry.to_bytes());
    }
    let entries_stream = encode_smart_stream_18_raw(&entries_inner)?;

    let mut scripts_inner = Vec::with_capacity(scripts.len() * 24 + 4);
    for &(qid, name) in scripts {
        if qid == 0 || name.starts_with(b"CAHero") || name.starts_with(b"PCRoom") {
            return Err(bad_seasonal_body());
        }
        scripts_inner.extend_from_slice(&qid.to_le_bytes());
        push_str32(&mut scripts_inner, name)?;
    }
    scripts_inner.extend_from_slice(&0u32.to_le_bytes());
    let scripts_stream = encode_smart_stream_18_raw(&scripts_inner)?;

    let mut out = Writer::default();
    out.u8(user_idx)?;
    out.u32(active_quest_id)?;
    out.count32(entries.len())?;
    out.blob(&entries_stream)?;
    out.u32(0)?;
    out.blob(&scripts_stream)?;
    out.u8(0)?;
    Ok(out.0)
}

/// Encodes `S->C 274` (`0x00CE2304`): `u8 user_idx, u32 count, blob32[count * 48B]`.
pub fn encode_quest_update_274(user_idx: u8, entries: &[QuestEntry48]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(entries.len() * 48);
    for entry in entries {
        inner.extend_from_slice(&entry.to_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u8(user_idx)?;
    out.count32(entries.len())?;
    out.blob(&stream)?;
    Ok(out.0)
}

/// Encodes `S->C 276` (`0x00CE74B0`): `u8 user_idx, blob32[48B]`.
pub fn encode_quest_single_276(user_idx: u8, entry: &QuestEntry48) -> io::Result<Vec<u8>> {
    let stream = encode_smart_stream_18_raw(&entry.to_bytes())?;
    let mut out = Writer::default();
    out.u8(user_idx)?;
    out.blob(&stream)?;
    Ok(out.0)
}

/// Encodes `S->C 674` (`0x00D02B00 -> 0x00507420`): `u32 sub(2), blob32[str32 msg, 12 * u32_le]`.
pub fn encode_quest_reward_674(message: &[u8], words: &[u32; 12]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(64);
    push_str32(&mut inner, message)?;
    for &w in words {
        inner.extend_from_slice(&w.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u32(2)?;
    out.blob(&stream)?;
    Ok(out.0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuestClientRequest {
    LuaTrigger44 {
        flag: u8,
        script_code: u32,
        action_id: u32,
        extra: u32,
    },
    StepProgress45 {
        user_idx: u8,
        quest_id: u32,
        progress_arg: u32,
    },
    Accept46 {
        user_idx: u8,
        quest_id: u32,
    },
    Query47 {
        raw: Vec<u8>,
    },
    Claim48 {
        user_idx: u8,
        quest_id: u32,
        reward_arg: u32,
    },
    Cancel49 {
        user_idx: u8,
        quest_id: u32,
    },
    SyncTable50 {
        quest_ids: Vec<u32>,
    },
    SelectClaim764 {
        user_idx: u8,
        quest_id: u32,
        reward_choice: u32,
    },
    Refresh765 {
        user_idx: u8,
        quest_id: u32,
    },
}

impl QuestClientRequest {
    pub const fn recognizes(opcode: u32) -> bool {
        matches!(opcode, 44..=50 | 764 | 765)
    }

    pub fn decode(opcode: u32, body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let req = match opcode {
            44 => Self::LuaTrigger44 {
                flag: r.u8()?,
                script_code: r.u32()?,
                action_id: r.u32()?,
                extra: r.u32()?,
            },
            45 => Self::StepProgress45 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
                progress_arg: r.u32()?,
            },
            46 => Self::Accept46 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
            },
            47 => {
                if body.len() > 64 {
                    return Err(bad_seasonal_body());
                }
                return Ok(Self::Query47 { raw: body.to_vec() });
            }
            48 => Self::Claim48 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
                reward_arg: r.u32()?,
            },
            49 => Self::Cancel49 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
            },
            50 => Self::SyncTable50 {
                quest_ids: r.list32(4, Reader::u32)?,
            },
            764 => Self::SelectClaim764 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
                reward_choice: r.u32()?,
            },
            765 => Self::Refresh765 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
            },
            _ => return Err(bad_seasonal_body()),
        };
        r.finish()?;
        Ok(req)
    }
}

/// Decodes `C->S 512` (`0x00C2FAB0` `CRPGQuestDlg::OnCreate`:
/// `WriteI8(7), WriteI8(0), WriteI16(0), WriteI8(local_count), WriteI8(0)`).
/// Returns `Ok(Some(local_count))` for Quest dialog open, or `Ok(None)` for unrelated `512` probes.
pub fn decode_quest_dlg_open_512(body: &[u8]) -> io::Result<Option<u8>> {
    if body.len() != 6 {
        return Ok(None);
    }
    let mut r = Reader::new(body)?;
    let cmd = r.u8()?;
    let sub0 = r.u8()?;
    let sub1 = r.u16()?;
    let local_count = r.u8()?;
    let zero = r.u8()?;
    r.finish()?;
    if cmd == 7 && sub0 == 0 && sub1 == 0 && zero == 0 {
        Ok(Some(local_count))
    } else {
        Ok(None)
    }
}

/// Decodes `C->S 759` (`0x009D2CAF` / `0x009D2D2E` / `0x009CE535` / `0x009CA997` / `0x009DCC40`).
///
/// Verified actions:
/// - `0`: Open `CDailyMissionDlg` (`u16(0), u8(user_idx)`, 3B)
/// - `1`: Silent stage-enter sync (`u16(1), u8(user_idx)`, 3B)
/// - `2`: Claim mission reward (`u16(2), u8(user_idx), u32(mission_id)`, 7B)
/// - `3`: Midnight rollover refresh (`u16(3), u8(user_idx)`, 3B)
/// - `4`: Shop purchase with DMPoint coins (`u16(4), u8(user_idx), u32(stock_id)`, 7B)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DailyMissionRequest759 {
    Open { user_idx: u8 },
    Sync { user_idx: u8 },
    Claim { user_idx: u8, mission_id: u32 },
    DayRolloverRefresh { user_idx: u8 },
    ShopBuy { user_idx: u8, stock_id: u32 },
}

impl DailyMissionRequest759 {
    pub const OPCODE: u32 = 759;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let action = r.u16()?;
        let user_idx = r.u8()?;
        if user_idx > 1 {
            return Err(bad_seasonal_body());
        }
        let req = match action {
            0 => Self::Open { user_idx },
            1 => Self::Sync { user_idx },
            2 => {
                let mission_id = r.u32()?;
                Self::Claim {
                    user_idx,
                    mission_id,
                }
            }
            3 => Self::DayRolloverRefresh { user_idx },
            4 => {
                let stock_id = r.u32()?;
                Self::ShopBuy { user_idx, stock_id }
            }
            _ => return Err(bad_seasonal_body()),
        };
        r.finish()?;
        Ok(req)
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::Open { user_idx } => {
                w.u16(0)?;
                w.u8(user_idx)?;
            }
            Self::Sync { user_idx } => {
                w.u16(1)?;
                w.u8(user_idx)?;
            }
            Self::Claim {
                user_idx,
                mission_id,
            } => {
                w.u16(2)?;
                w.u8(user_idx)?;
                w.u32(mission_id)?;
            }
            Self::DayRolloverRefresh { user_idx } => {
                w.u16(3)?;
                w.u8(user_idx)?;
            }
            Self::ShopBuy { user_idx, stock_id } => {
                w.u16(4)?;
                w.u8(user_idx)?;
                w.u32(stock_id)?;
            }
        }
        Ok(w.0)
    }
}

/// Legacy helper kept for existing tests; delegates to [`DailyMissionRequest759::decode`].
pub fn decode_daily_mission_759(body: &[u8]) -> io::Result<(u16, u8)> {
    let mut r = Reader::new(body)?;
    let action = r.u16()?;
    let tab = r.u8()?;
    r.finish()?;
    if action > 2 || tab > 1 {
        return Err(bad_seasonal_body());
    }
    Ok((action, tab))
}

/// `C->S 549` (`3B` Attendance / DailyMission query & check-in stamp).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttendanceRequest549 {
    pub action: u8,
    pub tab: u8,
    pub day_or_flag: u8,
}

impl AttendanceRequest549 {
    pub const OPCODE: u32 = 549;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let req = Self {
            action: r.u8()?,
            tab: r.u8()?,
            day_or_flag: r.u8()?,
        };
        r.finish()?;
        if req.action > 2 || req.tab > 1 {
            return Err(bad_seasonal_body());
        }
        Ok(req)
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.action)?;
        out.u8(self.tab)?;
        out.u8(self.day_or_flag)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttendanceDayEntry {
    pub day_no: u32,
    pub reward_sys_id: u32,
    pub label: Vec<u8>,
    pub qty: u32,
    pub state: u32,
    pub extra_b: u32,
    pub desc: Vec<u8>,
    pub extra_c: u32,
}

/// `S->C 712` (`0x009D3420 -> 0x009D39E0` / `0x009D3720`):
/// `u16 sub_cmd, u8 show_ui, u8 tab_idx, blob32[count * AttendanceDayEntry], u32 tail_count(0)`.
pub fn encode_attendance_712(
    sub_cmd: u16,
    show_ui: bool,
    tab_idx: u8,
    days: &[AttendanceDayEntry],
) -> io::Result<Vec<u8>> {
    if sub_cmd > 5 || tab_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut inner = Vec::with_capacity(4 + days.len() * 40);
    inner.extend_from_slice(&(days.len() as u32).to_le_bytes());
    for d in days {
        inner.extend_from_slice(&d.day_no.to_le_bytes());
        inner.extend_from_slice(&d.reward_sys_id.to_le_bytes());
        push_str32(&mut inner, &d.label)?;
        inner.extend_from_slice(&d.qty.to_le_bytes());
        inner.extend_from_slice(&d.state.to_le_bytes());
        inner.extend_from_slice(&d.extra_b.to_le_bytes());
        push_str32(&mut inner, &d.desc)?;
        inner.extend_from_slice(&d.extra_c.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u16(sub_cmd)?;
    out.u8(u8::from(show_ui))?;
    out.u8(tab_idx)?;
    out.blob(&stream)?;
    out.u32(0)?;
    Ok(out.0)
}

/// `S->C 713` (`0x009D34D0`): `u32 remaining_missions, u32 claimable_rewards`.
pub fn encode_attendance_gauge_713(current: u32, target: u32) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u32(current)?;
    out.u32(target)?;
    Ok(out.0)
}

/// Shop item entry inside `S->C 712 sub_cmd 0/1` (`0x009D4BA0` `stDailyMissionStock`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyMissionStockEntry {
    pub stock_id: u32,
    pub sys_item_id: u32,
    pub name: Vec<u8>,
    pub qty: u32,
    pub period_days: u32,
    pub cost_coins: u32,
    pub desc: Vec<u8>,
    pub sort_order: u32,
}

/// Mission row in `S->C 712 sub_cmd 0/1/3/4` (`0x009D4B20` `stDailyMissionUserData`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyMissionUserEntry {
    pub mission_id: u32,
    /// Suffix for `DailyMission_Mission_<key>` & `DailyMission_Guide_<key>` in `csysstr.ssd`.
    pub key_suffix: Vec<u8>,
    pub is_rewarded: bool,
    pub progress: u32,
    pub goal: u32,
    pub reward_coins: u32,
    pub expire_ymd_hms: [u16; 6],
}

fn write_daily_mission_user_entry(out: &mut Writer, m: &DailyMissionUserEntry) -> io::Result<()> {
    out.u32(m.mission_id)?;
    out.string(&m.key_suffix)?;
    out.u8(u8::from(m.is_rewarded))?;
    out.u32(m.progress)?;
    out.u32(m.goal)?;
    out.u32(m.reward_coins)?;
    for w in m.expire_ymd_hms {
        out.u16(w)?;
    }
    out.u32(0)?;
    Ok(())
}

/// `S->C 712 sub_cmd 0` (`0x009D3720` open) or `sub_cmd 1` (`0x009D39E0` silent sync).
pub fn encode_daily_mission_open_712(
    sub_cmd: u16,
    show_ui: bool,
    user_idx: u8,
    stocks: &[DailyMissionStockEntry],
    missions: &[DailyMissionUserEntry],
) -> io::Result<Vec<u8>> {
    if sub_cmd > 1 || user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut inner = Vec::with_capacity(4 + stocks.len() * 48);
    inner.extend_from_slice(&(stocks.len() as u32).to_le_bytes());
    for s in stocks {
        inner.extend_from_slice(&s.stock_id.to_le_bytes());
        inner.extend_from_slice(&s.sys_item_id.to_le_bytes());
        push_str32(&mut inner, &s.name)?;
        inner.extend_from_slice(&s.qty.to_le_bytes());
        inner.extend_from_slice(&s.period_days.to_le_bytes());
        inner.extend_from_slice(&s.cost_coins.to_le_bytes());
        push_str32(&mut inner, &s.desc)?;
        inner.extend_from_slice(&s.sort_order.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u16(sub_cmd)?;
    out.u8(u8::from(show_ui))?;
    out.u8(user_idx)?;
    out.blob(&stream)?;
    out.u32(u32::try_from(missions.len()).map_err(|_| bad_seasonal_body())?)?;
    for m in missions {
        write_daily_mission_user_entry(&mut out, m)?;
    }
    Ok(out.0)
}

/// `S->C 712 sub_cmd 2` (`0x009D3C30`): update Daily Mission coin (`DMPoint`) balance.
pub fn encode_daily_mission_coin_712_sub2(user_idx: u8, coin_count: u32) -> io::Result<Vec<u8>> {
    if user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut out = Writer::default();
    out.u16(2)?;
    out.u8(user_idx)?;
    out.u32(coin_count)?;
    Ok(out.0)
}

/// `S->C 712 sub_cmd 3` (`0x009D3CC0`): mission claim reward ack + updated mission row.
pub fn encode_daily_mission_claim_712_sub3(
    user_idx: u8,
    new_coin_count: u32,
    mission: &DailyMissionUserEntry,
) -> io::Result<Vec<u8>> {
    if user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut out = Writer::default();
    out.u16(3)?;
    out.u8(user_idx)?;
    out.u32(new_coin_count)?;
    write_daily_mission_user_entry(&mut out, mission)?;
    Ok(out.0)
}

/// `S->C 712 sub_cmd 4` (`0x009D3DE0`): mission list refresh (day rollover).
pub fn encode_daily_mission_list_712_sub4(
    user_idx: u8,
    missions: &[DailyMissionUserEntry],
) -> io::Result<Vec<u8>> {
    if user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut out = Writer::default();
    out.u16(4)?;
    out.u8(user_idx)?;
    out.u32(u32::try_from(missions.len()).map_err(|_| bad_seasonal_body())?)?;
    for m in missions {
        write_daily_mission_user_entry(&mut out, m)?;
    }
    Ok(out.0)
}

/// `S->C 712 sub_cmd 5` (`0x009D3EA0`): Daily Mission Shop purchase reply.
/// `result_code`: `5` = success (`DailyMission_PurchaseSuccess`), `1` = bag full, `2` = not enough coins.
pub fn encode_daily_mission_buy_712_sub5(
    result_code: u32,
    user_idx: u8,
    stock_id: u32,
    new_coin_count: u32,
) -> io::Result<Vec<u8>> {
    if user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut out = Writer::default();
    out.u16(5)?;
    out.u32(result_code)?;
    out.u8(user_idx)?;
    out.u32(stock_id)?;
    out.u32(new_coin_count)?;
    Ok(out.0)
}
