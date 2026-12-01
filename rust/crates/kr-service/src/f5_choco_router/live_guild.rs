use super::{C4Delivery, C4Error, C4GuildCommand, C4Result};
use crate::accounts::{self, GUILD_MEMBER_CAP, GuildRole, Player, SocialGuildView, Store};
use crate::choco_chat::CHAT_PLAYER_CAP;
use kr_wire::kr00967 as w;
use std::{collections::BTreeMap, num::NonZeroU8};

const PENDING_TTL: i64 = 300;
const PAGE_SIZE: u32 = 10;

#[derive(Default)]
struct GuildForm {
    introduction: String,
    minimum_level: u16,
    is_public: bool,
}

struct Invite {
    inviter: i64,
    inviter_name: String,
    invitee_name: String,
    guild: i64,
    expires: i64,
}

#[derive(Default)]
pub(crate) struct GuildSessions {
    invites: BTreeMap<i64, Invite>,
    applications: BTreeMap<i64, (i64, i64)>,
    // Schema 9 stores membership; it has no column for the create form.
    forms: BTreeMap<i64, GuildForm>,
}

impl GuildSessions {
    pub(crate) fn disconnect(&mut self, player: i64) {
        self.invites
            .retain(|target, invite| *target != player && invite.inviter != player);
    }

    pub(crate) fn dispatch(
        &mut self,
        store: &mut Store,
        actor: &Player,
        command: C4GuildCommand,
        peer: Option<&Player>,
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        use C4GuildCommand as Cmd;
        let id = actor.player_id;
        self.invites.retain(|_, invite| invite.expires > now);
        self.applications.retain(|_, (_, expires)| *expires > now);
        let reply = match command {
            Cmd::Check(req) => {
                local_name(actor, &req.local_name)?;
                // Reason values are local policy, not original-server evidence.
                let (reason, failed) =
                    match store.social_guild_name_available(id, &req.guild_name, now) {
                        Ok(true) => (0, false),
                        Ok(false) => (0, true),
                        Err(accounts::Error::InvalidInput) => (1, true),
                        Err(error) => return Err(error.into()),
                    };
                C4Delivery::packet(
                    id,
                    w::GuildNameResult::OPCODE,
                    w::GuildNameResult { reason, failed }.encode()?,
                )
            }
            Cmd::Create(req) => {
                local_name(actor, &req.local_name)?;
                let result = self.create(store, id, req, now)?;
                C4Delivery::packet(id, w::GuildCreateResult::OPCODE, result.encode()?)
            }
            Cmd::Overview(req) => {
                if req.local_index != 0 {
                    return Err(C4Error::InvalidTransition);
                }
                let view = store.social_guild_view(id, None, now)?;
                if req.guild_key != 0
                    && !view
                        .as_ref()
                        .is_some_and(|view| view.guild.id == i64::from(req.guild_key))
                {
                    return Err(C4Error::InvalidTransition);
                }
                self.overview(id, view.as_ref())?
            }
            Cmd::Detail(req) => {
                local_name(actor, &req.local_name)?;
                let view = store
                    .social_guild_view(id, Some(i64::from(req.guild_key)), now)?
                    .ok_or(C4Error::TargetUnavailable)?;
                C4Delivery::packet(id, w::GuildDetail::OPCODE, self.detail(&view)?.encode()?)
            }
            Cmd::Page(req) => {
                if req.page_size != PAGE_SIZE {
                    return Err(C4Error::InvalidTransition);
                }
                let offset = req
                    .page_index
                    .checked_mul(PAGE_SIZE)
                    .ok_or(C4Error::InvalidTransition)?;
                let view = own_guild(store, id, req.guild_key, now)?;
                let rows = view
                    .members
                    .iter()
                    .skip(offset as usize)
                    .take(PAGE_SIZE as usize)
                    .map(member_row)
                    .collect();
                C4Delivery::packet(
                    id,
                    w::GuildMemberPage::OPCODE,
                    w::GuildMemberPage(rows).encode()?,
                )
            }
            Cmd::Search(req) => {
                if req.query.is_empty()
                    || req.query.len() > 60
                    || req.query.chars().any(char::is_control)
                {
                    return Err(C4Error::InvalidTransition);
                }
                let query = req.query.to_lowercase();
                let view = own_guild(store, id, req.guild_key, now)?;
                let rows = view
                    .members
                    .iter()
                    .filter(|(_, name)| name.to_lowercase().contains(&query))
                    .map(member_row)
                    .collect();
                C4Delivery::packet(
                    id,
                    w::GuildMemberSearch::OPCODE,
                    w::GuildMemberSearch(rows).encode()?,
                )
            }
            Cmd::Invite(req) => {
                local_name(actor, &req.local_name)?;
                let target = peer.ok_or(C4Error::TargetUnavailable)?;
                let guild = i64::from(req.guild_key);
                store.social_guild_invite(
                    id,
                    target.player_id,
                    guild,
                    self.minimum_level(guild),
                    now,
                )?;
                let view = own_guild(store, id, req.guild_key, now)?;
                if self.invites.contains_key(&target.player_id)
                    || self.invites.len() >= CHAT_PLAYER_CAP
                {
                    return Err(C4Error::Full);
                }
                let pkt = w::GuildInvite {
                    first: actor.display_name.clone(),
                    second: view.guild.name,
                    first_number: req.guild_key,
                    // The image/aux key is not established by P467. Do not
                    // pass an arbitrary client-supplied value to the invitee.
                    second_number: 0,
                    third: target.display_name.clone(),
                };
                let body = pkt.encode()?;
                let expires = now
                    .checked_add(PENDING_TTL)
                    .ok_or(C4Error::InvalidTransition)?;
                self.invites.insert(
                    target.player_id,
                    Invite {
                        inviter: id,
                        inviter_name: pkt.first,
                        invitee_name: pkt.third,
                        guild,
                        expires,
                    },
                );
                C4Delivery::packet(target.player_id, w::GuildInvite::OPCODE, body)
            }
            Cmd::Answer(req) => {
                local_name(actor, &req.invitee_name)?;
                let invite = self
                    .invites
                    .get(&id)
                    .filter(|invite| {
                        invite.invitee_name == req.invitee_name
                            && invite.inviter_name == req.inviter_name
                    })
                    .ok_or(C4Error::InvalidTransition)?;
                if req.accepted {
                    store.social_guild_accept_invite(
                        invite.inviter,
                        id,
                        invite.guild,
                        self.minimum_level(invite.guild),
                        now,
                    )?;
                    self.invites.remove(&id);
                    self.applications.remove(&id);
                    let view = store.social_guild_view(id, None, now)?;
                    self.overview(id, view.as_ref())?
                } else {
                    let reply = C4Delivery::packet(
                        invite.inviter,
                        w::GuildInviteRefused::OPCODE,
                        w::GuildInviteRefused {
                            reason: 0,
                            name: actor.display_name.clone(),
                        }
                        .encode()?,
                    );
                    self.invites.remove(&id);
                    reply
                }
            }
            Cmd::Join(req) => {
                local_name(actor, &req.local_name)?;
                let guild = i64::from(req.guild_key);
                store.social_guild_join_eligible(id, guild, self.minimum_level(guild), now)?;
                if self.applications.contains_key(&id) || self.applications.len() >= CHAT_PLAYER_CAP
                {
                    return Err(C4Error::Full);
                }
                let expires = now
                    .checked_add(PENDING_TTL)
                    .ok_or(C4Error::InvalidTransition)?;
                self.applications.insert(id, (guild, expires));
                // P465 has no confirmed ACK. An officer can invite this
                // applicant; acceptance completes membership through 633.
                return Ok(Vec::new());
            }
            Cmd::Quit(req) => {
                local_name(actor, &req.local_name)?;
                store.leave_guild_self_service(id, i64::from(req.guild_key), now)?;
                self.disconnect(id);
                self.overview(id, None)?
            }
            Cmd::Cancel(req) => {
                local_name(actor, &req.local_name)?;
                self.applications
                    .remove(&id)
                    .ok_or(C4Error::InvalidTransition)?;
                return Ok(Vec::new());
            }
        };
        Ok(vec![reply])
    }

    pub(crate) fn inviter(&self, player: i64, now: i64) -> Option<i64> {
        self.invites
            .get(&player)
            .filter(|invite| invite.expires > now)
            .map(|invite| invite.inviter)
    }

    pub(crate) fn application(&self, player: i64, now: i64) -> Option<i64> {
        self.applications
            .get(&player)
            .filter(|(_, expires)| *expires > now)
            .map(|(id, _)| *id)
    }

    fn create(
        &mut self,
        store: &mut Store,
        player: i64,
        req: w::GuildCreate,
        now: i64,
    ) -> C4Result<w::GuildCreateResult> {
        let Ok(minimum_level) = u16::try_from(req.minimum_level) else {
            return Ok(w::GuildCreateResult::Failed);
        };
        let introduction = req.introduction;
        if !req.reserved_empty.is_empty()
            || req.password.len() > 128
            || introduction.len() > 600
            || introduction.chars().any(char::is_control)
            || self.forms.len() >= CHAT_PLAYER_CAP
        {
            return Ok(w::GuildCreateResult::Failed);
        }
        let guild = match store.create_guild(player, &req.guild_name, now) {
            Ok(guild) => guild,
            Err(accounts::Error::InvalidInput | accounts::Error::Conflict) => {
                return Ok(w::GuildCreateResult::Failed);
            }
            Err(error) => return Err(error.into()),
        };
        // Opcode 616 has no password field. A private form uses the same
        // officer-approved membership policy; do not keep plaintext secrets.
        self.forms.insert(
            guild.id,
            GuildForm {
                introduction,
                minimum_level,
                is_public: req.password.is_empty(),
            },
        );
        self.applications.remove(&player);
        self.invites.remove(&player);
        Ok(w::GuildCreateResult::Created {
            result: NonZeroU8::MIN,
            guild: w::GuildCreated {
                guild_name: guild.name,
                guild_key: wire_key(guild.id)?,
            },
        })
    }

    fn minimum_level(&self, guild: i64) -> u16 {
        self.forms.get(&guild).map_or(0, |form| form.minimum_level)
    }

    fn detail(&self, view: &SocialGuildView) -> C4Result<w::GuildDetail> {
        let form = self.forms.get(&view.guild.id);
        // Unmeasured aux and grade values are local projections for this
        // service; they are not used as credentials or authority.
        Ok(w::GuildDetail {
            guild_key: wire_key(view.guild.id)?,
            guild_name: view.guild.name.clone(),
            master_name: view.master_name.clone(),
            introduction: form.map_or_else(String::new, |f| f.introduction.clone()),
            is_public: form.is_some_and(|f| f.is_public),
            member_total: view.members.len() as u32,
            minimum_level: self.minimum_level(view.guild.id),
            creation_date_text: view.creation_date_text.clone(),
            aux_a: 0,
            guild_grade: 0,
            aux_b: 0,
            member_capacity: GUILD_MEMBER_CAP as u32,
        })
    }

    fn overview(&self, player: i64, view: Option<&SocialGuildView>) -> C4Result<C4Delivery> {
        let record =
            view.map(|view| self.detail(view))
                .transpose()?
                .map(|row| w::GuildOverviewRecord {
                    guild_key: row.guild_key,
                    guild_name: row.guild_name,
                    master_name: row.master_name,
                    is_public: u8::from(row.is_public),
                    introduction: row.introduction,
                    member_total: row.member_total,
                    minimum_level: row.minimum_level,
                    creation_date_text: row.creation_date_text,
                    aux_a: 0,
                    aux_flag: 0,
                    aux_b: 0,
                    aux_c: 0,
                    aux_d: 0,
                    aux_e: 0,
                    aux_text: String::new(),
                    aux_f: 0,
                });
        Ok(C4Delivery::packet(
            player,
            w::GuildOverview::OPCODE,
            w::GuildOverview { header: 0, record }.encode()?,
        ))
    }
}

fn local_name(player: &Player, claimed: &str) -> C4Result<()> {
    if player.display_name != claimed {
        return Err(C4Error::InvalidTransition);
    }
    Ok(())
}

fn wire_key(id: i64) -> C4Result<u32> {
    u32::try_from(id).map_err(|_| C4Error::InvalidTransition)
}

fn own_guild(store: &mut Store, player: i64, key: u32, now: i64) -> C4Result<SocialGuildView> {
    store
        .social_guild_view(player, None, now)?
        .filter(|view| view.guild.id == i64::from(key))
        .ok_or(C4Error::InvalidTransition)
}

fn member_row((member, name): &(accounts::GuildMember, String)) -> w::GuildMemberRow {
    w::GuildMemberRow {
        name: name.clone(),
        permission: match member.role {
            GuildRole::Leader => 3,
            GuildRole::Officer => 2,
            GuildRole::Member => 0,
        },
        aux_text: String::new(),
        guild_points: 0,
        aux_flag: 0,
        last_connection_text: String::new(),
    }
}
