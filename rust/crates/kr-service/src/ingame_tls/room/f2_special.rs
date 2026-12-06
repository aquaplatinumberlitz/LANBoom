//! Polite TLS room guards for Wave 3B / Wave 4 (`CA Hero` / Lua quest trigger `C->S 44`).
use crate::ingame_tls::Resources;
use kr_wire::kr00967::f2_special::LuaQuestTrigger44;
use std::io;

/// Politely consumes `C->S 44` (`13B` Lua quest/dialog trigger @ `0xFC3360`) with zero disconnects.
pub(crate) fn consume_lua_trigger_44(body: &[u8], resources: &Resources) -> io::Result<()> {
    if body.len() > 64 {
        return Err(io::Error::other("oversized lua quest trigger 44"));
    }
    let decoded = LuaQuestTrigger44::decode(body).ok();
    let _ = resources.events.try_send(serde_json::json!({
        "event": "lua_quest_trigger_44_ignored",
        "len": body.len(),
        "trigger_id": decoded.map(|d| d.trigger_id),
        "arg1": decoded.map(|d| d.arg1),
        "arg2": decoded.map(|d| d.arg2),
        "flag": decoded.map(|d| d.flag),
    }));
    Ok(())
}
