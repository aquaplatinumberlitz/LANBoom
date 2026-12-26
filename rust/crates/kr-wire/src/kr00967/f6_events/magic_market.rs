// Event-family codecs kept as a child module of `f6_events` to preserve its public API.
use super::*;

/// `MagicMarket` (`C->S 667` / `S->C 672` `u32 tag + blob32`) helpers.
pub fn encode_magic_market_reply_672(tag: u32, inner: &[u8]) -> io::Result<Vec<u8>> {
    let stream = encode_smart_stream_18_raw(inner)?;
    SeasonalBuffer {
        tag,
        payload: stream,
    }
    .encode(SeasonalBufferRoute::MagicMarketReply)
}

pub fn encode_magic_market_table_672(tag: u32, entries: &[(&[u8], u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 16);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(name, val) in entries {
        push_str32(&mut inner, name)?;
        inner.extend_from_slice(&val.to_le_bytes());
    }
    encode_magic_market_reply_672(tag, &inner)
}

pub fn encode_magic_market_open_672_tag0(mode: u8, err_code: u8, flag: u8) -> io::Result<Vec<u8>> {
    encode_magic_market_reply_672(0, &[mode, err_code, flag])
}

pub fn encode_magic_market_disassemble_672_tag8(
    err_code: u8,
    rewards: &[(u32, u32)],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(3 + rewards.len() * 8);
    inner.push(0);
    inner.push(err_code);
    inner.push(u8::try_from(rewards.len()).map_err(|_| bad_seasonal_body())?);
    for &(sys_id, qty) in rewards {
        inner.extend_from_slice(&sys_id.to_le_bytes());
        inner.extend_from_slice(&qty.to_le_bytes());
    }
    encode_magic_market_reply_672(8, &inner)
}

pub fn encode_magic_market_craft_672_tag11(
    err_code: u8,
    sys_item_id: u32,
    qty: u32,
    desc: &[u8],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(22 + desc.len());
    inner.push(0);
    inner.push(err_code);
    inner.extend_from_slice(&sys_item_id.to_le_bytes());
    inner.extend_from_slice(&qty.to_le_bytes());
    inner.extend_from_slice(&0u32.to_le_bytes());
    inner.extend_from_slice(&0u32.to_le_bytes());
    push_str32(&mut inner, desc)?;
    encode_magic_market_reply_672(11, &inner)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicMarketDisassembleItem {
    pub sys_item_id: u32,
    pub qty: u32,
    pub item_sn: u32,
}

/// Decode `C->S 667 tag 2` inner (`0x007C39C0`: `u8 tab_mode, u8 count, count * (u32 sys_item_id, u32 qty, u32 item_sn)`).
pub fn decode_magic_market_disassemble_667_tag2(
    inner: &[u8],
) -> io::Result<(u8, Vec<MagicMarketDisassembleItem>)> {
    if inner.len() < 2 {
        return Err(bad_seasonal_body());
    }
    let tab_mode = inner[0];
    let count = usize::from(inner[1]);
    if count > 64 || inner.len() < 2 + count * 12 {
        return Err(bad_seasonal_body());
    }
    let mut items = Vec::with_capacity(count);
    let mut off = 2;
    for _ in 0..count {
        let sys_item_id = u32::from_le_bytes(inner[off..off + 4].try_into().expect("4B"));
        let qty = u32::from_le_bytes(inner[off + 4..off + 8].try_into().expect("4B"));
        let item_sn = u32::from_le_bytes(inner[off + 8..off + 12].try_into().expect("4B"));
        items.push(MagicMarketDisassembleItem {
            sys_item_id,
            qty,
            item_sn,
        });
        off += 12;
    }
    Ok((tab_mode, items))
}

/// Decode `C->S 667 tag 3` inner (`0x007C3980`: `u8 tab_mode, u32 prod_id, u32 stuff_group_id`).
pub fn decode_magic_market_craft_667_tag3(inner: &[u8]) -> io::Result<(u8, u32, u32)> {
    if inner.len() < 9 {
        return Err(bad_seasonal_body());
    }
    let tab_mode = inner[0];
    let prod_id = u32::from_le_bytes(inner[1..5].try_into().expect("4B"));
    let stuff_group_id = u32::from_le_bytes(inner[5..9].try_into().expect("4B"));
    Ok((tab_mode, prod_id, stuff_group_id))
}

/// `S->C 672 tag 5` (`__OnUpdateProductionList`, `0x0052D8B0`):
/// `u8 count + count * (u32 prod_id, u32 stuff_group_id, u32 display_sys_item_id)`.
pub fn encode_magic_market_prod_list_672_tag5(entries: &[(u32, u32, u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 12);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(prod_id, stuff_group_id, display_sys_item_id) in entries {
        inner.extend_from_slice(&prod_id.to_le_bytes());
        inner.extend_from_slice(&stuff_group_id.to_le_bytes());
        inner.extend_from_slice(&display_sys_item_id.to_le_bytes());
    }
    encode_magic_market_reply_672(5, &inner)
}

/// `S->C 672 tag 3` (`__OnUpdateProductionStuffList`, `0x0052DB00`):
/// `u8 count + count * (u32 stuff_group_id, u32 material_sys_item_id, u32 required_qty)`.
pub fn encode_magic_market_prod_stuff_672_tag3(entries: &[(u32, u32, u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 12);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(stuff_group_id, material_sys_item_id, required_qty) in entries {
        inner.extend_from_slice(&stuff_group_id.to_le_bytes());
        inner.extend_from_slice(&material_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&required_qty.to_le_bytes());
    }
    encode_magic_market_reply_672(3, &inner)
}

/// `S->C 672 tag 4` (`__OnUpdateProductionReward`, `0x0052D9D0`):
/// `u8 count + count * (u32 prod_id, u32 reward_sys_item_id, u32 reward_qty, u32 period_days)`.
pub fn encode_magic_market_prod_reward_672_tag4(
    entries: &[(u32, u32, u32, u32)],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 16);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(prod_id, reward_sys_item_id, reward_qty, period_days) in entries {
        inner.extend_from_slice(&prod_id.to_le_bytes());
        inner.extend_from_slice(&reward_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&reward_qty.to_le_bytes());
        inner.extend_from_slice(&period_days.to_le_bytes());
    }
    encode_magic_market_reply_672(4, &inner)
}

/// `S->C 672 tag 6` (`__OnUpdateSynthesisRewardProb`, `0x0052E440`):
/// `u8 count + count * (u32, u32, u32, u32)`.
pub fn encode_magic_market_syn_prob_672_tag6(
    entries: &[(u32, u32, u32, u32)],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 16);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(a, b, c, d) in entries {
        inner.extend_from_slice(&a.to_le_bytes());
        inner.extend_from_slice(&b.to_le_bytes());
        inner.extend_from_slice(&c.to_le_bytes());
        inner.extend_from_slice(&d.to_le_bytes());
    }
    encode_magic_market_reply_672(6, &inner)
}

/// `S->C 672 tag 17` (`__OnUpdateSynthesisPowderMenu`, `0x0052E310`):
/// `u8 count + count * (u32 powder_sys_item_id, u32 grade, u32 bonus, str32 name)`.
pub fn encode_magic_market_powder_menu_672_tag17(
    entries: &[(u32, u32, u32, &[u8])],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 24);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(sys_id, grade, bonus, name) in entries {
        inner.extend_from_slice(&sys_id.to_le_bytes());
        inner.extend_from_slice(&grade.to_le_bytes());
        inner.extend_from_slice(&bonus.to_le_bytes());
        push_str32(&mut inner, name)?;
    }
    encode_magic_market_reply_672(17, &inner)
}

pub fn decode_magic_market_request_667(body: &[u8]) -> io::Result<(u32, Vec<u8>)> {
    let buf = SeasonalBuffer::decode(SeasonalBufferRoute::MagicMarketRequest, body)?;
    let inner = decode_smart_stream_18(&buf.payload, 4096)?;
    Ok((buf.tag, inner))
}
