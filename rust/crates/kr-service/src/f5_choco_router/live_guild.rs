use super::{C4Delivery, C4Error, C4GuildCommand, C4Result};
use crate::accounts::{
    self, GUILD_MEMBER_CAP, Player, SocialGuildApplyOutcome, SocialGuildDirectoryEntry,
    SocialGuildMarkOutcome, SocialGuildMemberDetail, SocialGuildRenameOutcome, SocialGuildView,
    Store,
};
use crate::choco_chat::CHAT_PLAYER_CAP;
use kr_wire::kr00967::{
    self as w,
    inventory::{Inventory316, InventoryTail},
    text949x::clamp_utf8_box_text,
};
use std::{collections::BTreeMap, num::NonZeroU8};

const PENDING_TTL: i64 = 300;
const PAGE_SIZE: u32 = 10;

struct Invite {
    inviter: i64,
    inviter_name: String,
    invitee_name: String,
    guild: i64,
    expires: i64,
}

#[derive(Default)]
pub(crate) struct GuildSessions {
    unlock_all: bool,
    invites: BTreeMap<i64, Invite>,
}

impl GuildSessions {
    pub(crate) fn set_unlock_all(&mut self, unlock_all: bool) {
        self.unlock_all = unlock_all;
    }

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
        match command {
            Cmd::Check(req) => {
                local_name_or_empty(actor, &req.local_name)?;
                let (reason, failed) =
                    match store.social_guild_name_available(id, &req.guild_name, now) {
                        Ok(true) => (0, false),
                        Ok(false) => (1, true),
                        Err(accounts::Error::InvalidInput) => (3, true),
                        Err(error) => return Err(error.into()),
                    };
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildNameResult::OPCODE,
                    w::GuildNameResult { reason, failed }.encode()?,
                )])
            }
            Cmd::Create(req) => {
                local_name_or_empty(actor, &req.local_name)?;
                let result = self.create(store, actor, req, now)?;
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildCreateResult::OPCODE,
                    result.encode()?,
                )])
            }
            Cmd::SimpleCreate(req) => {
                local_name_or_empty(actor, &req.local_name)?;
                match store.social_create_guild_with_settings(
                    id,
                    &req.guild_name,
                    true,
                    "",
                    1,
                    "",
                    now,
                ) {
                    Ok(guild) => {
                        self.invites.remove(&id);
                        let created = w::GuildCreateResult::Created {
                            result: NonZeroU8::MIN,
                            guild: w::GuildCreated {
                                guild_name: guild.name,
                                guild_key: wire_key(guild.id)?,
                            },
                        };
                        Ok(vec![C4Delivery::packet(
                            id,
                            w::GuildCreateResult::OPCODE,
                            created.encode()?,
                        )])
                    }
                    Err(accounts::Error::InvalidInput) => Ok(vec![
                        C4Delivery::packet(
                            id,
                            w::GuildNameResult::OPCODE,
                            w::GuildNameResult {
                                reason: 3,
                                failed: true,
                            }
                            .encode()?,
                        ),
                        C4Delivery::packet(
                            id,
                            w::GuildCreateResult::OPCODE,
                            w::GuildCreateResult::Failed.encode()?,
                        ),
                    ]),
                    Err(accounts::Error::Conflict) => {
                        let in_guild = store.guild_for_player(id, now)?.is_some();
                        let mut out = Vec::new();
                        if !in_guild {
                            out.push(C4Delivery::packet(
                                id,
                                w::GuildNameResult::OPCODE,
                                w::GuildNameResult {
                                    reason: 1,
                                    failed: true,
                                }
                                .encode()?,
                            ));
                        }
                        out.push(C4Delivery::packet(
                            id,
                            w::GuildCreateResult::OPCODE,
                            w::GuildCreateResult::Failed.encode()?,
                        ));
                        Ok(out)
                    }
                    Err(error) => Err(error.into()),
                }
            }
            Cmd::Overview(req) => {
                if req.local_index != 0 {
                    return Err(C4Error::InvalidTransition);
                }
                let view = store.social_guild_view(id, None, now)?;
                // Guildless accounts querying 611 always receive a clean `found = 0` overview.
                let Some(ref current) = view else {
                    return Ok(vec![self.overview(id, None)?]);
                };
                if req.guild_key != 0 && current.guild.id != i64::from(req.guild_key) {
                    // Client UI tabs can carry a cached/uninitialized key; project actor's actual guild.
                    return Ok(vec![self.overview(id, Some(current))?]);
                }
                Ok(vec![self.overview(id, Some(current))?])
            }
            Cmd::Detail(req) => {
                local_name_or_empty(actor, &req.local_name)?;
                let target_guild = (req.guild_key != 0).then_some(i64::from(req.guild_key));
                let view = store
                    .social_guild_view(id, target_guild, now)?
                    .ok_or(C4Error::TargetUnavailable)?;
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildDetail::OPCODE,
                    self.detail(&view)?.encode()?,
                )])
            }
            Cmd::Browse(req) => {
                local_name_or_empty(actor, &req.requester_name)?;
                let (entries, total_count) = store.social_guild_browse(
                    id,
                    req.offset,
                    req.filter_public != 0,
                    PAGE_SIZE,
                    now,
                )?;
                let rows = entries
                    .into_iter()
                    .map(directory_row)
                    .collect::<C4Result<Vec<_>>>()?;
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildBrowsePage::OPCODE,
                    w::GuildBrowsePage { rows, total_count }.encode()?,
                )])
            }
            Cmd::KeywordSearch(req) => {
                local_name_or_empty(actor, &req.requester_name)?;
                let rows = if req.keyword.trim().is_empty() {
                    Vec::new()
                } else {
                    match store.social_guild_keyword_search(
                        id,
                        &req.keyword,
                        req.offset,
                        PAGE_SIZE,
                        now,
                    ) {
                        Ok(entries) => entries
                            .into_iter()
                            .map(directory_row)
                            .collect::<C4Result<Vec<_>>>()?,
                        Err(accounts::Error::InvalidInput) => Vec::new(),
                        Err(error) => return Err(error.into()),
                    }
                };
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildKeywordSearchPage::OPCODE,
                    w::GuildKeywordSearchPage(rows).encode()?,
                )])
            }
            Cmd::Page(req) => {
                if !(1..=50).contains(&req.page_size) {
                    return Err(C4Error::InvalidTransition);
                }
                let offset = req
                    .page_index
                    .checked_mul(req.page_size)
                    .ok_or(C4Error::InvalidTransition)?;
                let view = own_guild(store, id, req.guild_key, now)?;
                let rows = view
                    .member_details
                    .iter()
                    .skip(offset as usize)
                    .take(req.page_size as usize)
                    .map(member_view_row)
                    .collect();
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildMemberPage::OPCODE,
                    w::GuildMemberPage(rows).encode()?,
                )])
            }
            Cmd::ControlMembers(req) => {
                let limit = req.limit.clamp(1, 50) as usize;
                let view = own_guild(store, id, req.guild_key, now)?;
                let rows = view
                    .member_details
                    .iter()
                    .skip(req.offset as usize)
                    .take(limit)
                    .map(member_detail_row)
                    .collect();
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildControlMemberPage::OPCODE,
                    w::GuildControlMemberPage(rows).encode()?,
                )])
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
                    .member_details
                    .iter()
                    .filter(|d| d.display_name.to_lowercase().contains(&query))
                    .map(member_view_row)
                    .collect();
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildMemberSearch::OPCODE,
                    w::GuildMemberSearch(rows).encode()?,
                )])
            }
            Cmd::Applicants(req) => {
                local_name_or_empty(actor, &req.requester_name)?;
                let guild_id = resolve_own_guild_id(store, id, req.guild_key, now)?;
                let list = store.social_guild_list_applicants(id, guild_id, req.offset, 20, now)?;
                let rows = list
                    .into_iter()
                    .map(|a| w::GuildApplicantRow {
                        applicant_name: a.display_name,
                        level: a.level,
                        apply_date: a.apply_date_text,
                        intro: a.intro,
                    })
                    .collect();
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildApplicantList::OPCODE,
                    w::GuildApplicantList(rows).encode()?,
                )])
            }
            Cmd::BbsPage(req) => {
                let Some(view) = store.social_guild_view(id, None, now)? else {
                    return Ok(vec![C4Delivery::packet(
                        id,
                        w::GuildBbsPage::OPCODE,
                        w::GuildBbsPage {
                            total_posts: 0,
                            rows: Vec::new(),
                        }
                        .encode()?,
                    )]);
                };
                let guild_id = view.guild.id;
                let offset = u32::from(req.page).saturating_mul(6);
                let (posts, total_posts) =
                    store.social_guild_list_posts(id, guild_id, "bbs", offset, 6, now)?;
                let rows = posts
                    .into_iter()
                    .map(|p| w::GuildPostRow {
                        post_id: p.id,
                        author: clamp_utf8_box_text(&p.author_name, 110, 1, 16, false),
                        date: clamp_utf8_box_text(&p.body, 410, 1, 70, true),
                        content: clamp_utf8_box_text(&p.created_date_text, 84, 1, 10, false),
                    })
                    .collect();
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildBbsPage::OPCODE,
                    w::GuildBbsPage { total_posts, rows }.encode()?,
                )])
            }
            Cmd::NoticeList(req) => {
                local_name_or_empty(actor, &req.requester_name)?;
                let target = (req.guild_key != 0).then_some(i64::from(req.guild_key));
                let view = match store.social_guild_view(id, target, now)? {
                    Some(v) => Some(v),
                    None => store.social_guild_view(id, None, now)?,
                };
                let Some(view) = view else {
                    return Ok(vec![C4Delivery::packet(
                        id,
                        w::GuildNoticeList::OPCODE,
                        w::GuildNoticeList(Vec::new()).encode()?,
                    )]);
                };
                let (posts, _) =
                    store.social_guild_list_posts(id, view.guild.id, "notice", 0, 20, now)?;
                let mut rows: Vec<w::GuildPostRow> = posts
                    .into_iter()
                    .map(|p| {
                        let raw_title = if p.title.is_empty() {
                            &p.author_name
                        } else {
                            &p.title
                        };
                        w::GuildPostRow {
                            post_id: p.id,
                            author: clamp_utf8_box_text(raw_title, 220, 1, 40, true),
                            date: clamp_utf8_box_text(&p.body, 225, 6, 240, false),
                            content: clamp_utf8_box_text(&p.created_date_text, 84, 1, 10, false),
                        }
                    })
                    .collect();
                if rows.is_empty() && !view.introduction.trim().is_empty() {
                    rows.push(w::GuildPostRow {
                        post_id: 0,
                        author: clamp_utf8_box_text(&view.introduction, 220, 1, 40, true),
                        date: clamp_utf8_box_text(&view.introduction, 225, 6, 240, false),
                        content: clamp_utf8_box_text(&view.creation_date_text, 84, 1, 10, false),
                    });
                }
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildNoticeList::OPCODE,
                    w::GuildNoticeList(rows).encode()?,
                )])
            }
            Cmd::Post(cmd) => {
                let sub_op = cmd.sub_op();
                let res = match cmd {
                    w::GuildPostCommand::SetNotice { guild_key, content } => {
                        let guild_id = resolve_own_guild_id(store, id, guild_key, now)?;
                        let safe_body = clamp_utf8_box_text(&content, 410, 1, 70, true);
                        store
                            .social_guild_write_post(id, guild_id, "bbs", "", &safe_body, now)
                            .map(|_| ())
                    }
                    w::GuildPostCommand::DeleteBbs { guild_key, post_id } => {
                        let guild_id = resolve_own_guild_id(store, id, guild_key, now)?;
                        store.social_guild_delete_post(id, guild_id, "bbs", post_id, now)
                    }
                    w::GuildPostCommand::WriteBbs {
                        guild_key,
                        title,
                        body,
                    } => {
                        let guild_id = resolve_own_guild_id(store, id, guild_key, now)?;
                        let safe_title = clamp_utf8_box_text(&title, 220, 1, 40, true);
                        let safe_body = clamp_utf8_box_text(&body, 225, 6, 240, false);
                        store
                            .social_guild_write_post(
                                id,
                                guild_id,
                                "notice",
                                &safe_title,
                                &safe_body,
                                now,
                            )
                            .map(|_| ())
                    }
                    w::GuildPostCommand::DeleteNotice { guild_key, post_id } => {
                        let guild_id = resolve_own_guild_id(store, id, guild_key, now)?;
                        store.social_guild_delete_post(id, guild_id, "notice", post_id, now)
                    }
                    w::GuildPostCommand::EditPost {
                        guild_key,
                        post_id,
                        title,
                        body,
                    } => {
                        let guild_id = resolve_own_guild_id(store, id, guild_key, now)?;
                        let safe_title = clamp_utf8_box_text(&title, 220, 1, 40, true);
                        let safe_body = clamp_utf8_box_text(&body, 225, 6, 240, false);
                        store.social_guild_edit_post(
                            id,
                            guild_id,
                            post_id,
                            &safe_title,
                            &safe_body,
                            now,
                        )
                    }
                };
                let ok = match res {
                    Ok(()) => 1,
                    Err(accounts::Error::InvalidInput | accounts::Error::Conflict) => 0,
                    Err(error) => return Err(error.into()),
                };
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildPostAck::OPCODE,
                    w::GuildPostAck { sub_op, ok }.encode()?,
                )])
            }
            Cmd::MemberAction(action) => {
                let sub_op = action.sub_op();
                match action {
                    w::GuildMemberAction::ApproveApplicants {
                        guild_key,
                        applicants,
                    } => {
                        let guild_id = resolve_own_guild_id(store, id, guild_key, now)?;
                        match store.social_guild_approve_applicants(id, guild_id, &applicants, now)
                        {
                            Ok(approved) => {
                                let mut out = vec![C4Delivery::packet(
                                    id,
                                    w::GuildActionResult::OPCODE,
                                    w::GuildActionResult {
                                        action_type: sub_op,
                                        ok: 1,
                                        err_code: 0,
                                    }
                                    .encode()?,
                                )];
                                if let Some(view) =
                                    store.social_guild_view(id, Some(guild_id), now)?
                                {
                                    let gkey = wire_key(view.guild.id)?;
                                    for member in approved {
                                        let join_ok = w::GuildJoinResult {
                                            code: 1,
                                            sub_flag: 0,
                                            guild_name: view.guild.name.clone(),
                                            guild_key: gkey,
                                            guild_mark: view.guild_mark,
                                        }
                                        .encode()?;
                                        out.push(C4Delivery::packet(
                                            member.player_id,
                                            w::GuildJoinResult::OPCODE,
                                            join_ok,
                                        ));
                                        out.push(self.overview(member.player_id, Some(&view))?);
                                    }
                                }
                                Ok(out)
                            }
                            Err(accounts::Error::Exhausted) => Ok(vec![C4Delivery::packet(
                                id,
                                w::GuildActionResult::OPCODE,
                                w::GuildActionResult {
                                    action_type: sub_op,
                                    ok: 0,
                                    err_code: 3,
                                }
                                .encode()?,
                            )]),
                            Err(accounts::Error::InvalidInput | accounts::Error::Conflict) => {
                                Ok(vec![C4Delivery::packet(
                                    id,
                                    w::GuildActionResult::OPCODE,
                                    w::GuildActionResult {
                                        action_type: sub_op,
                                        ok: 0,
                                        err_code: 1,
                                    }
                                    .encode()?,
                                )])
                            }
                            Err(error) => Err(error.into()),
                        }
                    }
                    w::GuildMemberAction::RejectApplicants {
                        guild_key,
                        applicants,
                    } => {
                        let guild_id = resolve_own_guild_id(store, id, guild_key, now)?;
                        let ok = u8::from(
                            store
                                .social_guild_reject_applicants(id, guild_id, &applicants, now)
                                .is_ok(),
                        );
                        Ok(vec![C4Delivery::packet(
                            id,
                            w::GuildActionResult::OPCODE,
                            w::GuildActionResult {
                                action_type: sub_op,
                                ok,
                                err_code: u8::from(ok == 0),
                            }
                            .encode()?,
                        )])
                    }
                    w::GuildMemberAction::RoleOrKick {
                        guild_key,
                        member_name,
                        role_or_kick,
                    } => {
                        let guild_id = resolve_own_guild_id(store, id, guild_key, now)?;
                        match store.social_guild_role_or_kick(
                            id,
                            guild_id,
                            &member_name,
                            role_or_kick,
                            now,
                        ) {
                            Ok(kicked) => {
                                let mut out = vec![C4Delivery::packet(
                                    id,
                                    w::GuildActionResult::OPCODE,
                                    w::GuildActionResult {
                                        action_type: sub_op,
                                        ok: 1,
                                        err_code: 0,
                                    }
                                    .encode()?,
                                )];
                                if let Some(kicked_id) = kicked {
                                    self.disconnect(kicked_id);
                                    out.push(C4Delivery::packet(
                                        kicked_id,
                                        w::GuildKicked::OPCODE,
                                        w::GuildKicked.encode()?,
                                    ));
                                }
                                Ok(out)
                            }
                            Err(accounts::Error::InvalidInput | accounts::Error::Conflict) => {
                                Ok(vec![C4Delivery::packet(
                                    id,
                                    w::GuildActionResult::OPCODE,
                                    w::GuildActionResult {
                                        action_type: sub_op,
                                        ok: 0,
                                        err_code: 1,
                                    }
                                    .encode()?,
                                )])
                            }
                            Err(error) => Err(error.into()),
                        }
                    }
                    w::GuildMemberAction::TransferMaster {
                        guild_key,
                        target_name,
                    } => {
                        let guild_id = resolve_own_guild_id(store, id, guild_key, now)?;
                        match store.social_guild_transfer_master_named(
                            id,
                            guild_id,
                            &target_name,
                            now,
                        ) {
                            Ok(successor) => {
                                let mut out = vec![C4Delivery::packet(
                                    id,
                                    w::GuildActionResult::OPCODE,
                                    w::GuildActionResult {
                                        action_type: sub_op,
                                        ok: 1,
                                        err_code: 0,
                                    }
                                    .encode()?,
                                )];
                                if let Some(view) =
                                    store.social_guild_view(successor, Some(guild_id), now)?
                                {
                                    out.push(self.overview(successor, Some(&view))?);
                                }
                                Ok(out)
                            }
                            Err(accounts::Error::InvalidInput | accounts::Error::Conflict) => {
                                Ok(vec![C4Delivery::packet(
                                    id,
                                    w::GuildActionResult::OPCODE,
                                    w::GuildActionResult {
                                        action_type: sub_op,
                                        ok: 0,
                                        err_code: 1,
                                    }
                                    .encode()?,
                                )])
                            }
                            Err(error) => Err(error.into()),
                        }
                    }
                }
            }
            Cmd::UpdateSettings(req) => {
                let guild_id = resolve_own_guild_id(store, id, req.guild_key, now)?;
                let safe_intro = if req.introduction.len() <= 600
                    && !req
                        .introduction
                        .chars()
                        .any(|c| c.is_control() && c != '\n' && c != '\r')
                {
                    clamp_utf8_box_text(&req.introduction, 215, 4, 160, false)
                } else {
                    req.introduction.clone()
                };
                let ack = match store.social_guild_set_settings(
                    id,
                    guild_id,
                    req.is_public != 0,
                    &req.password,
                    req.minimum_level,
                    &safe_intro,
                    now,
                ) {
                    Ok(()) => w::GuildSettingsAck::Updated {
                        is_public: u8::from(req.is_public != 0),
                        minimum_level: req.minimum_level,
                    },
                    Err(accounts::Error::InvalidInput | accounts::Error::Conflict) => {
                        w::GuildSettingsAck::Failed
                    }
                    Err(error) => return Err(error.into()),
                };
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildSettingsAck::OPCODE,
                    ack.encode()?,
                )])
            }
            Cmd::Invite(req) => {
                local_name(actor, &req.local_name)?;
                let target = peer.ok_or(C4Error::TargetUnavailable)?;
                let guild = i64::from(req.guild_key);
                let view = own_guild(store, id, req.guild_key, now)?;
                let min_lv = u16::try_from(view.min_level).unwrap_or(u16::MAX);
                store.social_guild_invite(id, target.player_id, guild, min_lv, now)?;
                if self.invites.contains_key(&target.player_id)
                    || self.invites.len() >= CHAT_PLAYER_CAP
                {
                    return Err(C4Error::Full);
                }
                let pkt = w::GuildInvite {
                    first: actor.display_name.clone(),
                    second: view.guild.name,
                    first_number: req.guild_key,
                    second_number: view.guild_mark,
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
                Ok(vec![C4Delivery::packet(
                    target.player_id,
                    w::GuildInvite::OPCODE,
                    body,
                )])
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
                    let min_lv = store
                        .social_guild_view(invite.inviter, Some(invite.guild), now)?
                        .and_then(|v| u16::try_from(v.min_level).ok())
                        .unwrap_or(1);
                    store.social_guild_accept_invite(
                        invite.inviter,
                        id,
                        invite.guild,
                        min_lv,
                        now,
                    )?;
                    self.invites.remove(&id);
                    let view = store.social_guild_view(id, None, now)?;
                    Ok(vec![self.overview(id, view.as_ref())?])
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
                    Ok(vec![reply])
                }
            }
            Cmd::Join(req) => {
                local_name_or_empty(actor, &req.local_name)?;
                let guild_id = i64::from(req.guild_key);
                let result = match store.social_guild_apply(id, guild_id, now)? {
                    SocialGuildApplyOutcome::Pending {
                        guild_name,
                        guild_mark,
                    } => w::GuildJoinResult {
                        code: 2,
                        sub_flag: 0,
                        guild_name,
                        guild_key: req.guild_key,
                        guild_mark,
                    },
                    SocialGuildApplyOutcome::Overflow {
                        guild_name,
                        guild_mark,
                    } => w::GuildJoinResult {
                        code: 3,
                        sub_flag: 0,
                        guild_name,
                        guild_key: req.guild_key,
                        guild_mark,
                    },
                    SocialGuildApplyOutcome::LevelLimit {
                        guild_name,
                        guild_mark,
                    } => w::GuildJoinResult {
                        code: 4,
                        sub_flag: 0,
                        guild_name,
                        guild_key: req.guild_key,
                        guild_mark,
                    },
                    SocialGuildApplyOutcome::AlreadyApplied => w::GuildJoinResult {
                        code: 5,
                        sub_flag: 0,
                        guild_name: String::new(),
                        guild_key: req.guild_key,
                        guild_mark: 0,
                    },
                    SocialGuildApplyOutcome::AlreadyInGuild => w::GuildJoinResult {
                        code: 6,
                        sub_flag: 0,
                        guild_name: String::new(),
                        guild_key: req.guild_key,
                        guild_mark: 0,
                    },
                    SocialGuildApplyOutcome::NotFound => w::GuildJoinResult {
                        code: 0,
                        sub_flag: 0,
                        guild_name: String::new(),
                        guild_key: req.guild_key,
                        guild_mark: 0,
                    },
                };
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildJoinResult::OPCODE,
                    result.encode()?,
                )])
            }
            Cmd::Quit(req) => {
                local_name_or_empty(actor, &req.local_name)?;
                let guild_id = resolve_own_guild_id(store, id, req.guild_key, now)?;
                let view = store
                    .social_guild_view(id, Some(guild_id), now)?
                    .ok_or(C4Error::InvalidTransition)?;
                if view.guild.leader_player_id == id && view.members.len() == 1 {
                    store.disband_guild(id, guild_id, now)?;
                } else {
                    store.leave_guild_self_service(id, guild_id, now)?;
                }
                self.disconnect(id);
                Ok(vec![
                    C4Delivery::packet(
                        id,
                        w::GuildQuitResult::OPCODE,
                        w::GuildQuitResult { ok: 1 }.encode()?,
                    ),
                    self.overview(id, None)?,
                ])
            }
            Cmd::EntryOrQuit632(req) => {
                // `C->S 632` (`0x10C85FE` in `CGuildJoinAdminWnd::Init`) queries total pending
                // guild applicants (`S->C 477` -> `0x10D8664 -> 0x10C84C0`, `u32 total_applicants`)
                // every time a Guild Master opens `TRANG CÁ NHÂN`.
                let guild_id = resolve_own_guild_id(store, id, req.guild_key, now)?;
                let count = store
                    .social_guild_list_applicants(id, guild_id, 0, 500, now)?
                    .len() as u32;
                let body = kr_wire::write_uint(u64::from(count), kr_wire::Width::U32)
                    .map_err(std::io::Error::other)?;
                Ok(vec![C4Delivery::packet(id, 477, body)])
            }
            Cmd::Cancel(req) => {
                local_name_or_empty(actor, &req.local_name)?;
                if !store.social_guild_cancel_application(id, now)? {
                    return Err(C4Error::InvalidTransition);
                }
                Ok(vec![C4Delivery::packet(
                    id,
                    w::GuildActionResult::OPCODE,
                    w::GuildActionResult {
                        action_type: 0,
                        ok: 1,
                        err_code: 0,
                    }
                    .encode()?,
                )])
            }
            Cmd::Mark(req) => {
                // Opening MyPage / Guild menu emits a 2-byte `80(0, 0)` probe even on a guild
                // master; only mutate/reply on explicit non-zero mark submits.
                if req.local_index == 0 && req.mark_data == 0 {
                    return Ok(Vec::new());
                }
                let mut out = Vec::new();
                let outcome =
                    store.social_guild_change_mark(id, req.mark_data, self.unlock_all, now)?;
                let reply = match outcome {
                    SocialGuildMarkOutcome::Updated {
                        guild_mark,
                        consumed_sys_id,
                    } => {
                        if let Some(sys_id) = consumed_sys_id {
                            out.push(C4Delivery::packet(
                                id,
                                Inventory316::OPCODE,
                                Inventory316 {
                                    a: req.local_index,
                                    b: sys_id,
                                    c: 1,
                                    tail: InventoryTail(Vec::new()),
                                }
                                .encode()?,
                            ));
                        }
                        w::GuildMarkResult::Updated {
                            guild_mark,
                            local_index: req.local_index,
                        }
                    }
                    SocialGuildMarkOutcome::NotMember => w::GuildMarkResult::Failed {
                        code: NonZeroU8::new(w::GuildMarkResult::ERR_NOT_MEMBER).unwrap(),
                    },
                    SocialGuildMarkOutcome::NotMaster => w::GuildMarkResult::Failed {
                        code: NonZeroU8::new(w::GuildMarkResult::ERR_NOT_MASTER).unwrap(),
                    },
                    SocialGuildMarkOutcome::NoTicket => w::GuildMarkResult::Failed {
                        code: NonZeroU8::MIN,
                    },
                };
                out.push(C4Delivery::packet(
                    id,
                    w::GuildMarkResult::OPCODE,
                    reply.encode()?,
                ));
                Ok(out)
            }
            Cmd::MarkReady567 => Ok(Vec::new()),
            Cmd::Rename(req) => {
                let mut out = Vec::new();
                let target_name = match &req {
                    w::GuildRenameRequest::Check { .. } => None,
                    w::GuildRenameRequest::Submit { new_name, .. } => Some(new_name.as_str()),
                };
                match store.social_guild_rename(id, target_name, self.unlock_all, now)? {
                    SocialGuildRenameOutcome::NotMaster => out.push(C4Delivery::packet(
                        id,
                        w::GuildRenameResult::OPCODE,
                        w::GuildRenameResult::NotMaster.encode()?,
                    )),
                    SocialGuildRenameOutcome::NoTicket => out.push(C4Delivery::packet(
                        id,
                        w::GuildRenameResult::OPCODE,
                        w::GuildRenameResult::NoItem.encode()?,
                    )),
                    SocialGuildRenameOutcome::Confirm => out.push(C4Delivery::packet(
                        id,
                        w::GuildRenameResult::OPCODE,
                        w::GuildRenameResult::Confirm { step: 0 }.encode()?,
                    )),
                    SocialGuildRenameOutcome::DuplicateOrInvalid(reason) => {
                        out.push(C4Delivery::packet(
                            id,
                            w::GuildNameResult::OPCODE,
                            w::GuildNameResult {
                                reason,
                                failed: true,
                            }
                            .encode()?,
                        ));
                    }
                    SocialGuildRenameOutcome::Renamed {
                        new_name,
                        consumed_sys_id,
                    } => {
                        if let Some(sys_id) = consumed_sys_id {
                            out.push(C4Delivery::packet(
                                id,
                                Inventory316::OPCODE,
                                Inventory316 {
                                    a: 0,
                                    b: sys_id,
                                    c: 1,
                                    tail: InventoryTail(Vec::new()),
                                }
                                .encode()?,
                            ));
                        }
                        out.push(C4Delivery::packet(
                            id,
                            w::GuildRenameResult::OPCODE,
                            w::GuildRenameResult::Renamed { new_name }.encode()?,
                        ));
                    }
                }
                Ok(out)
            }
        }
    }

    pub(crate) fn inviter(&self, player: i64, now: i64) -> Option<i64> {
        self.invites
            .get(&player)
            .filter(|invite| invite.expires > now)
            .map(|invite| invite.inviter)
    }

    pub(crate) fn application(
        &self,
        store: &mut Store,
        player: i64,
        now: i64,
    ) -> C4Result<Option<i64>> {
        Ok(store.social_guild_pending_application(player, now)?)
    }

    fn create(
        &mut self,
        store: &mut Store,
        actor: &Player,
        req: w::GuildCreate,
        now: i64,
    ) -> C4Result<w::GuildCreateResult> {
        let player = actor.player_id;
        let Ok(minimum_level) = u16::try_from(req.minimum_level) else {
            return Ok(w::GuildCreateResult::Failed);
        };
        // `CGuildMakeDlg::OnOK` (`0x10C52D0..0x10C54AD`) serializes `CUserMan::GetLocalPlayerName`
        // (`master_name`) into field 4 (`reserved_empty`), while synthetic wire tests pass `""`.
        if (!req.reserved_empty.is_empty()
            && !actor.display_name.eq_ignore_ascii_case(&req.reserved_empty))
            || req.password.len() > 128
            || req.introduction.len() > 600
            || req
                .introduction
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\r')
        {
            return Ok(w::GuildCreateResult::Failed);
        }
        let is_public = req.password.is_empty();
        let safe_intro = clamp_utf8_box_text(&req.introduction, 215, 4, 160, false);
        let guild = match store.social_create_guild_with_settings(
            player,
            &req.guild_name,
            is_public,
            &req.password,
            minimum_level,
            &safe_intro,
            now,
        ) {
            Ok(guild) => guild,
            Err(accounts::Error::InvalidInput | accounts::Error::Conflict) => {
                return Ok(w::GuildCreateResult::Failed);
            }
            Err(error) => return Err(error.into()),
        };
        self.invites.remove(&player);
        Ok(w::GuildCreateResult::Created {
            result: NonZeroU8::MIN,
            guild: w::GuildCreated {
                guild_name: guild.name,
                guild_key: wire_key(guild.id)?,
            },
        })
    }

    fn detail(&self, view: &SocialGuildView) -> C4Result<w::GuildDetail> {
        Ok(w::GuildDetail {
            guild_key: wire_key(view.guild.id)?,
            guild_name: view.guild.name.clone(),
            master_name: view.master_name.clone(),
            introduction: clamp_utf8_box_text(&view.introduction, 215, 4, 160, false),
            is_public: view.is_public,
            member_total: view.members.len() as u32,
            minimum_level: u16::try_from(view.min_level.max(1)).unwrap_or(1),
            creation_date_text: clamp_utf8_box_text(&view.creation_date_text, 84, 1, 10, false),
            aux_a: 0,
            guild_grade: 1,
            aux_b: GUILD_MEMBER_CAP as u32,
            member_capacity: view.guild_mark,
        })
    }

    fn overview(&self, player: i64, view: Option<&SocialGuildView>) -> C4Result<C4Delivery> {
        let record = view
            .map(|v| {
                let gkey = wire_key(v.guild.id)?;
                let my_detail = v
                    .member_details
                    .iter()
                    .find(|d| d.member.player_id == player);
                let my_wire_role = my_detail.map_or(0, |d| u32::from(d.wire_role));
                let my_join_date = my_detail.map_or_else(
                    || clamp_utf8_box_text(&v.creation_date_text, 84, 1, 10, false),
                    |d| clamp_utf8_box_text(&d.join_date_text, 84, 1, 10, false),
                );
                Ok::<_, C4Error>(w::GuildOverviewRecord {
                    guild_key: gkey,
                    guild_name: v.guild.name.clone(),
                    master_name: v.master_name.clone(),
                    is_public: u8::from(v.is_public),
                    introduction: if v.is_public {
                        String::new()
                    } else {
                        v.join_password.clone()
                    },
                    member_total: v.members.len() as u32,
                    minimum_level: u16::try_from(v.min_level.max(1)).unwrap_or(1),
                    creation_date_text: clamp_utf8_box_text(
                        &v.creation_date_text,
                        84,
                        1,
                        10,
                        false,
                    ),
                    aux_a: 0,
                    aux_flag: 0,
                    aux_b: 1,
                    aux_c: v.guild_mark,
                    aux_d: 0,
                    aux_e: my_wire_role,
                    aux_text: my_join_date,
                    aux_f: GUILD_MEMBER_CAP as u32,
                })
            })
            .transpose()?;
        let header = record.as_ref().map_or(0, |r| r.guild_key);
        Ok(C4Delivery::packet(
            player,
            w::GuildOverview::OPCODE,
            w::GuildOverview { header, record }.encode()?,
        ))
    }
}

fn local_name(player: &Player, claimed: &str) -> C4Result<()> {
    if player.display_name != claimed {
        return Err(C4Error::InvalidTransition);
    }
    Ok(())
}

fn local_name_or_empty(player: &Player, claimed: &str) -> C4Result<()> {
    if !claimed.is_empty() && !player.display_name.eq_ignore_ascii_case(claimed) {
        return Err(C4Error::InvalidTransition);
    }
    Ok(())
}

fn wire_key(id: i64) -> C4Result<u32> {
    u32::try_from(id).map_err(|_| C4Error::InvalidTransition)
}

fn resolve_own_guild_id(store: &mut Store, player: i64, _key: u32, now: i64) -> C4Result<i64> {
    // `CGuildWnd::Init` (`0x10D821A`) seeds sub-tab guild keys from `CUserMan::GetLocalPlayerGuildKey`,
    // which can carry a cached/uninitialized value before relogin; always project the actor's own guild.
    let view = store
        .social_guild_view(player, None, now)?
        .ok_or(C4Error::InvalidTransition)?;
    Ok(view.guild.id)
}

fn own_guild(store: &mut Store, player: i64, _key: u32, now: i64) -> C4Result<SocialGuildView> {
    store
        .social_guild_view(player, None, now)?
        .ok_or(C4Error::InvalidTransition)
}

fn directory_row(entry: SocialGuildDirectoryEntry) -> C4Result<w::GuildDirectoryRow> {
    Ok(w::GuildDirectoryRow {
        guild_key: wire_key(entry.guild_id)?,
        guild_name: entry.name,
        master_name: entry.master_name,
        is_public: u8::from(entry.is_public),
        member_count: entry.member_count,
        guild_points: 0,
        creation_date_text: entry.creation_date_text,
        guild_mark: entry.guild_mark,
        minimum_level: entry.min_level,
        member_capacity: GUILD_MEMBER_CAP as u16,
    })
}

/// `S->C 464` (`0x10D5B80` / `0x10D54CF`) and `S->C 460` (`0x10D5DB0`):
/// `permission` (`+0x18`) is the role index (`0`=NormalUser, `1`=Operator, `2`=SubMaster, `3`=Master),
/// `aux_flag` (`+0x38`) selects bright active font when non-zero, and `last_connection_text` (`+0x3C`)
/// renders in the `Truy cập` column.
fn member_view_row(detail: &SocialGuildMemberDetail) -> w::GuildMemberRow {
    w::GuildMemberRow {
        name: detail.display_name.clone(),
        permission: u32::from(detail.wire_role),
        aux_text: detail.join_date_text.clone(),
        guild_points: 0,
        aux_flag: 1,
        last_connection_text: detail.join_date_text.clone(),
    }
}

fn member_detail_row(detail: &SocialGuildMemberDetail) -> w::GuildMemberRow {
    w::GuildMemberRow {
        name: detail.display_name.clone(),
        permission: detail.level,
        aux_text: detail.join_date_text.clone(),
        guild_points: 0,
        aux_flag: detail.wire_role,
        last_connection_text: String::new(),
    }
}
