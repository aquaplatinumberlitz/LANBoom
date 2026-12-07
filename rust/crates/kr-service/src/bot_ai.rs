//! 4-Layer Human-Like AI Bot Engine and 3-Tier Opt-In/Toggle Policy.
//!
//! Bots connect through the real loopback QUIC + authenticated companion UDP
//! tunnel without adding capacity flags, identity aliases, or special-case
//! branches to `room::Room` or `room_relay::Lease`.

pub mod brain;
pub mod manager;
pub mod peer;
pub mod policy;
#[cfg(test)]
mod tests;

pub use brain::{
    BotAction, BotBrain, BrainWorld, CellKind, Facing, FloorItem, LiveBomb, PeerLifeState,
    PeerStatus, PeerUdpState, UDP_MOVE_FRAME_LEN, UDP_MOVE_INTERVAL, decode_udp_movement,
    encode_udp_movement, encode_udp_movement_raw,
};
pub(crate) use manager::BotManagerConfig;
pub use manager::{BotManager, BotRoomMapSnapshot, BotRoomSnapshot};
pub use policy::{
    BOT_DISPLAY_NAMES, BOT_LOGIN_PREFIX, BotDifficulty, BotIdentity, BotMode, BotPreferenceStore,
    DifficultyProfile, MAX_BOT_ACCOUNTS, POPULAR_BOT_CHARACTERS, bot_cosmetics_for_index,
    bot_identity, is_reserved_bot_login,
};
