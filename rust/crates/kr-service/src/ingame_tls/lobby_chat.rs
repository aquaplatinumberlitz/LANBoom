//! One directory per prelogin listener. A visit exists only after lobby entry
//! and is dropped at room selection or disconnect.
use crate::account_bridge::local::{LocalAuthority, native::Driver};
use std::{
    collections::HashMap,
    io,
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
pub(super) struct Directory(Mutex<HashMap<u64, Entry>>);

struct Scope {
    current: AtomicBool,
    owner: LocalAuthority,
}

pub(super) struct Visit {
    directory: Arc<Directory>,
    scope: Arc<Scope>,
    incoming: mpsc::Receiver<Message>,
}

pub(super) struct Message {
    source: Weak<Scope>,
    pub(super) opcode: u32,
    pub(super) body: Arc<[u8]>,
}

impl Directory {
    pub(super) fn enter(self: &Arc<Self>, owner: LocalAuthority) -> io::Result<Visit> {
        let mut entries = self
            .0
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
        Ok(Visit {
            directory: self.clone(),
            scope: Arc::new(Scope {
                current: AtomicBool::new(true),
                owner,
            }),
            incoming,
        })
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
            .0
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
                source: Arc::downgrade(&self.scope),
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
            .0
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
                let notice = kr_wire::kr00967::room_chat28_literal(&format!(
                    "[Whisper] {target_name} is not in lobby"
                ))?;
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
                source: Arc::downgrade(&self.scope),
                opcode: 25,
                body: body.into(),
            });
        }
        self_permit.send(Message {
            source: Arc::downgrade(&self.scope),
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
        let Some(scope) = self.source.upgrade() else {
            return false;
        };
        scope.current() && scope.owner.inspect().await.is_ok() && scope.current()
    }

    pub(super) fn source_still_current(&self) -> bool {
        self.source.upgrade().is_some_and(|scope| scope.current())
    }
}

impl Drop for Visit {
    fn drop(&mut self) {
        self.scope.current.store(false, Ordering::Release);
        if let Ok(mut entries) = self.directory.0.lock() {
            entries.remove(&self.scope.owner.connection());
        }
    }
}
