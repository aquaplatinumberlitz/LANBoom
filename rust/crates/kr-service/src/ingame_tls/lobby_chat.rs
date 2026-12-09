//! One directory per prelogin listener. A visit exists only after lobby entry
//! and is dropped at room selection or disconnect.
use super::NoticeLocale;
use crate::account_bridge::local::{LocalAuthority, native::Driver};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::mpsc;

pub(super) const QUEUE: usize = 8;
const VISITS: usize = 128;

struct Entry {
    display_name: String,
    sender: mpsc::Sender<Message>,
}

#[derive(Default)]
pub(crate) struct Directory {
    entries: Mutex<HashMap<u64, Entry>>,
    locales: HashMap<i64, NoticeLocale>,
}

struct Scope {
    current: AtomicBool,
    owner: LocalAuthority,
    notice_locale: NoticeLocale,
}

pub(super) struct Visit {
    directory: Arc<Directory>,
    scope: Arc<Scope>,
    incoming: mpsc::Receiver<Message>,
}

enum MessageSource {
    Player(Weak<Scope>),
    System,
}

pub(crate) struct Message {
    source: MessageSource,
    pub(crate) opcode: u32,
    pub(crate) body: Arc<[u8]>,
}

impl Directory {
    #[cfg(test)]
    pub(crate) fn register_test_listener(
        &self,
        conn_id: u64,
        display_name: &str,
    ) -> mpsc::Receiver<Message> {
        let (outgoing, incoming) = mpsc::channel(QUEUE);
        self.entries.lock().unwrap().insert(
            conn_id,
            Entry {
                display_name: display_name.to_owned(),
                sender: outgoing,
            },
        );
        incoming
    }
    /// Optional private operator preferences read once at listener startup.
    /// For `accounts.sqlite`, `accounts.sqlite.notice-locales.json` maps
    /// authenticated account IDs to locale codes, e.g. `{"42":"vi"}`.
    pub(crate) fn for_database(database: &Path) -> io::Result<Self> {
        const MAX_BYTES: u64 = 64 * 1024;
        let mut path = database.as_os_str().to_os_string();
        path.push(".notice-locales.json");
        let path = PathBuf::from(path);
        match crate::platform::private_file(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            result => result?,
        };
        let mut json = Vec::new();
        fs::File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut json)?;
        if json.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("notice locale preferences too large"));
        }
        let locales: HashMap<i64, NoticeLocale> = serde_json::from_slice(&json)?;
        if locales.keys().any(|&account| account <= 0) {
            return Err(io::Error::other("invalid notice locale account ID"));
        }
        Ok(Self {
            locales,
            ..Self::default()
        })
    }

    pub(super) fn enter(self: &Arc<Self>, owner: LocalAuthority) -> io::Result<Visit> {
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| io::Error::other("lobby chat directory unavailable"))?;
        if !owner.current() || entries.contains_key(&owner.connection()) || entries.len() >= VISITS
        {
            return Err(io::Error::other("lobby chat visit denied"));
        }
        let (outgoing, incoming) = mpsc::channel(QUEUE);
        entries.insert(
            owner.connection(),
            Entry {
                display_name: owner.player().display_name.clone(),
                sender: outgoing,
            },
        );
        let notice_locale = self
            .locales
            .get(&owner.player().account_id)
            .copied()
            .unwrap_or_default();
        Ok(Visit {
            directory: self.clone(),
            scope: Arc::new(Scope {
                current: AtomicBool::new(true),
                owner,
                notice_locale,
            }),
            incoming,
        })
    }

    pub(crate) fn broadcast_system_notice(&self, body28: &[u8]) -> io::Result<usize> {
        let entries = self
            .entries
            .lock()
            .map_err(|_| io::Error::other("lobby chat directory unavailable"))?;
        let shared: Arc<[u8]> = Arc::from(body28);
        let mut delivered = 0usize;
        for entry in entries.values() {
            if let Ok(permit) = entry.sender.try_reserve() {
                permit.send(Message {
                    source: MessageSource::System,
                    opcode: 28,
                    body: shared.clone(),
                });
                delivered = delivered.saturating_add(1);
            }
        }
        Ok(delivered)
    }

    /// Deliver `S->C 91` (room listing refresh) followed by `S->C 26` (room invite popup)
    /// to an online Lobby player matched case-insensitively by `target_name`.
    pub(crate) fn deliver_room_invite(
        &self,
        sender_conn: u64,
        target_name: &str,
        listing91: &[u8],
        build_invite26: impl FnOnce(&str) -> io::Result<Vec<u8>>,
    ) -> io::Result<bool> {
        let entries = self
            .entries
            .lock()
            .map_err(|_| io::Error::other("lobby chat directory unavailable"))?;
        let Some((&target_conn, entry)) = entries
            .iter()
            .find(|(_, entry)| entry.display_name.eq_ignore_ascii_case(target_name))
        else {
            return Ok(false);
        };
        if target_conn == sender_conn {
            return Ok(false);
        }
        let invite_body = build_invite26(&entry.display_name)?;
        let Ok(permits) = entry.sender.try_reserve_many(2) else {
            return Ok(false);
        };
        let mut iter = permits.into_iter();
        if let Some(p1) = iter.next() {
            p1.send(Message {
                source: MessageSource::System,
                opcode: 91,
                body: Arc::from(listing91),
            });
        }
        if let Some(p2) = iter.next() {
            p2.send(Message {
                source: MessageSource::System,
                opcode: 26,
                body: Arc::from(invite_body),
            });
        }
        Ok(true)
    }

    /// Check whether an online Lobby connection matches `target_name` (case-insensitive).
    pub(crate) fn is_player_online(&self, target_name: &str) -> bool {
        let Ok(entries) = self.entries.lock() else {
            return false;
        };
        entries
            .values()
            .any(|entry| entry.display_name.eq_ignore_ascii_case(target_name))
    }

    /// Push ordered `(opcode, body)` server frames to an online Lobby player matched
    /// case-insensitively by `target_name` (used e.g. for live Direct Gift `S->C 315` + `230`).
    pub(crate) fn deliver_packets_to_player(
        &self,
        target_name: &str,
        packets: &[(u32, Vec<u8>)],
    ) -> io::Result<bool> {
        if packets.is_empty() || packets.len() > QUEUE {
            return Ok(false);
        }
        let entries = self
            .entries
            .lock()
            .map_err(|_| io::Error::other("lobby chat directory unavailable"))?;
        let Some((_, entry)) = entries
            .iter()
            .find(|(_, entry)| entry.display_name.eq_ignore_ascii_case(target_name))
        else {
            return Ok(false);
        };
        let Ok(permits) = entry.sender.try_reserve_many(packets.len()) else {
            return Ok(false);
        };
        for (permit, (opcode, body)) in permits.into_iter().zip(packets.iter()) {
            permit.send(Message {
                source: MessageSource::System,
                opcode: *opcode,
                body: Arc::from(body.as_slice()),
            });
        }
        Ok(true)
    }
}

impl Scope {
    fn current(&self) -> bool {
        self.current.load(Ordering::Acquire) && self.owner.current()
    }
}

impl Visit {
    pub(super) async fn send(&self, request: &[u8]) -> io::Result<()> {
        let body =
            kr_wire::kr00967::chat28_from18(&self.scope.owner.player().display_name, request)?;
        self.scope
            .owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        let entries = self
            .directory
            .entries
            .lock()
            .map_err(|_| io::Error::other("lobby chat directory unavailable"))?;
        if !self.scope.current() {
            return Err(io::Error::other("lobby chat sender retired"));
        }
        let permits = entries
            .values()
            .map(|entry| entry.sender.try_reserve())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| io::Error::other("lobby chat recipient queue unavailable"))?;
        let body: Arc<[u8]> = body.into();
        for permit in permits {
            permit.send(Message {
                source: MessageSource::Player(Arc::downgrade(&self.scope)),
                opcode: 28,
                body: body.clone(),
            });
        }
        Ok(())
    }

    /// Route one lobby whisper (`C->S 22` -> `S->C 25` to target + sender echo,
    /// or an `S->C 28` notice to sender when the target is not in lobby).
    pub(super) async fn send_whisper(&self, request: &[u8]) -> io::Result<bool> {
        let (target_name, text) = kr_wire::kr00967::whisper22(request)?;
        self.scope
            .owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        let sender_name = &self.scope.owner.player().display_name;
        let self_conn = self.scope.owner.connection();
        let entries = self
            .directory
            .entries
            .lock()
            .map_err(|_| io::Error::other("lobby chat directory unavailable"))?;
        if !self.scope.current() {
            return Err(io::Error::other("lobby chat sender retired"));
        }
        let target = entries
            .iter()
            .find(|(_, entry)| entry.display_name.eq_ignore_ascii_case(&target_name))
            .map(|(&conn, entry)| (conn, entry.display_name.as_str()));
        let (delivered, self_opcode, self_body, target_delivery) = match target {
            Some((target_conn, resolved_name)) if target_conn != self_conn => {
                let (to_target, to_sender) =
                    kr_wire::kr00967::whisper25_pair(sender_name, resolved_name, &text)?;
                let permit = entries[&target_conn]
                    .sender
                    .try_reserve()
                    .map_err(|_| io::Error::other("lobby whisper recipient queue unavailable"))?;
                (true, 25, to_sender, Some((permit, to_target)))
            }
            Some((_, resolved_name)) => {
                let (to_self, _) =
                    kr_wire::kr00967::whisper25_pair(sender_name, resolved_name, &text)?;
                (true, 25, to_self, None)
            }
            None => {
                let notice = self
                    .scope
                    .notice_locale
                    .whisper_target_offline(&target_name)?;
                (false, 28, notice, None)
            }
        };
        let self_permit = entries
            .get(&self_conn)
            .ok_or_else(|| io::Error::other("lobby whisper sender missing"))?
            .sender
            .try_reserve()
            .map_err(|_| io::Error::other("lobby whisper sender queue unavailable"))?;
        if let Some((permit, body)) = target_delivery {
            permit.send(Message {
                source: MessageSource::Player(Arc::downgrade(&self.scope)),
                opcode: 25,
                body: body.into(),
            });
        }
        self_permit.send(Message {
            source: MessageSource::Player(Arc::downgrade(&self.scope)),
            opcode: self_opcode,
            body: self_body.into(),
        });
        Ok(delivered)
    }

    pub(super) fn receive(&mut self) -> Option<Message> {
        self.incoming.try_recv().ok()
    }
}

impl Message {
    pub(super) async fn source_is_current(&self) -> bool {
        match &self.source {
            MessageSource::System => true,
            MessageSource::Player(weak) => {
                let Some(scope) = weak.upgrade() else {
                    return false;
                };
                scope.current() && scope.owner.inspect().await.is_ok() && scope.current()
            }
        }
    }

    pub(super) fn source_still_current(&self) -> bool {
        match &self.source {
            MessageSource::System => true,
            MessageSource::Player(weak) => weak.upgrade().is_some_and(|scope| scope.current()),
        }
    }
}

impl Drop for Visit {
    fn drop(&mut self) {
        self.scope.current.store(false, Ordering::Release);
        if let Ok(mut entries) = self.directory.entries.lock() {
            entries.remove(&self.scope.owner.connection());
        }
    }
}
