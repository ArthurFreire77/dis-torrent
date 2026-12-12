// Despacho dos frames recebidos (handle_frame). O match por familia de frame
// fica nos irmaos frames_<familia>.rs; aqui so o prologo e a ordem das chamadas.

use super::*;

#[allow(unreachable_code)] // em build sem as variantes cfg-gated o match é exaustivo
pub(super) async fn handle_frame(
    engine: &Arc<NetworkEngine>,
    peer_fp: &str,
    peer_pubkey: &str,
    peer_nick: &str,
    frame: SecureFrame,
) -> Result<()> {
    engine.diag_update(peer_fp, |d| {
        d.last_rx_ms = crate::identity::now_ms();
    });
    if let SecureFrame::CallRoom {
        call_id,
        conv_id,
        kind,
        state,
        participants,
        ts,
    } = &frame
    {
        engine.room_receive_at(
            peer_fp,
            call_id,
            conv_id,
            kind,
            state,
            participants.clone(),
            *ts,
        );
        return Ok(());
    }
    if matches!(
        frame,
        SecureFrame::CallInvite { .. }
            | SecureFrame::CallAccept { .. }
            | SecureFrame::CallReject { .. }
            | SecureFrame::CallEnd { .. }
            | SecureFrame::CallOffer { .. }
            | SecureFrame::CallAnswer { .. }
            | SecureFrame::CallIce { .. }
            | SecureFrame::SoundShareOffer { .. }
            | SecureFrame::SoundShareResponse { .. }
            | SecureFrame::SoundShareChunk { .. }
            | SecureFrame::CallAddParticipant { .. }
            | SecureFrame::ScreenShareOffer { .. }
            | SecureFrame::ScreenShareAnswer { .. }
    ) {
        if engine.netlimiter.allow_call_signal(peer_fp) == Decision::Blocked {
            return Err(DistorrentError::Protocol(
                "sinalização de chamada descartada (rate limit)".into(),
            ));
        }
        let is_friend = engine.is_accepted_friend(peer_fp);
        let call_id = call_id_do_frame(&frame);
        let shares_chamada = call_id
            .as_ref()
            .map(|cid| engine.store.is_in_call(cid, &engine.identity.fingerprint))
            .unwrap_or(false);
        let shares_group = engine
            .store
            .group_convs_with_peer(peer_fp)
            .map(|v| !v.is_empty())
            .unwrap_or(false);
        let grupo_convite = match &frame {
            SecureFrame::CallInvite { group: true, .. } => true,
            SecureFrame::CallAddParticipant { kind, .. } => !kind.is_empty(),
            _ => false,
        };
        let grupo_conhecido = shares_group
            && call_id.as_ref().is_some_and(|cid| {
                engine.store.get_call_host(cid).ok().flatten().as_deref() == Some(peer_fp)
                    && engine.store.is_in_call(cid, peer_fp)
            });
        let canal_voz = call_id
            .as_deref()
            .map(|cid| engine.voice_signal_allowed(cid, peer_fp))
            .unwrap_or(false);
        // 1:1 exige amizade aceita; grupo e canal valem pelo vínculo verificado.
        // O convite 1:1 passa por aqui para o f_calls aplicar a opção de aceitar
        // estranhos (e bloquear quem está na lista) sem derrubar o link.
        let convite_1a1 = matches!(&frame, SecureFrame::CallInvite { group: false, .. });
        let permitido = convite_1a1
            || (!engine.is_blocked(peer_fp)
                && (is_friend
                    || shares_chamada
                    || canal_voz
                    || grupo_conhecido
                    || (grupo_convite && shares_group)));
        if !permitido {
            if let SecureFrame::CallInvite { call_id, .. } = &frame {
                let _ = engine.queue_or_send_call_frame(
                    peer_fp,
                    SecureFrame::CallReject {
                        call_id: call_id.clone(),
                        reason: "convite de chamada sem vínculo com um grupo em comum".into(),
                    },
                );
            }
            return Err(DistorrentError::Protocol(
                "sinalização de chamada sem vínculo autorizado".into(),
            ));
        }
    }
    match &frame {
        SecureFrame::Msg { .. }
        | SecureFrame::Ack { .. }
        | SecureFrame::Read { .. }
        | SecureFrame::ChannelMsg { .. }
        | SecureFrame::ChannelAck { .. } => {
            return f_message::handle_message(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::Ping { .. }
        | SecureFrame::Pong { .. }
        | SecureFrame::PeerExchange { .. }
        | SecureFrame::PeerRelayPut { .. }
        | SecureFrame::PeerRelayGet { .. }
        | SecureFrame::PeerRelayData { .. }
        | SecureFrame::Bye { .. }
        | SecureFrame::Punch { .. } => {
            return f_peer::handle_peer(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::FriendRequest { .. }
        | SecureFrame::FriendAccept { .. }
        | SecureFrame::FriendReject { .. }
        | SecureFrame::FriendRemove { .. } => {
            return f_friends::handle_friends(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::JoinCommunity { .. }
        | SecureFrame::CommunityState { .. }
        | SecureFrame::CommunityKicked { .. }
        | SecureFrame::ChannelReorder { .. }
        | SecureFrame::CommunitySyncRequest { .. }
        | SecureFrame::CommunityOwnerOffer(_)
        | SecureFrame::CommunityOwnerChanged { .. } => {
            return f_community::handle_community(engine, peer_fp, peer_pubkey, peer_nick, frame)
                .await;
        }
        SecureFrame::GroupCreated { .. }
        | SecureFrame::GroupMemberAdded { .. }
        | SecureFrame::GroupDeleted { .. } => {
            return f_groups::handle_groups(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::CallInvite { .. }
        | SecureFrame::CallRinging { .. }
        | SecureFrame::CallAccept { .. }
        | SecureFrame::CallReject { .. }
        | SecureFrame::CallEnd { .. }
        | SecureFrame::CallOffer { .. }
        | SecureFrame::CallAnswer { .. }
        | SecureFrame::CallIce { .. }
        | SecureFrame::SoundShareOffer { .. }
        | SecureFrame::SoundShareResponse { .. }
        | SecureFrame::SoundShareChunk { .. }
        | SecureFrame::CallAddParticipant { .. }
        | SecureFrame::CallRoom { .. }
        | SecureFrame::ScreenShareOffer { .. }
        | SecureFrame::ScreenShareAnswer { .. } => {
            return f_calls::handle_calls(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::VoiceJoin { .. }
        | SecureFrame::VoiceLeave { .. }
        | SecureFrame::VoiceState { .. } => {
            return f_voice::handle_voice(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::FileAnnounce { .. }
        | SecureFrame::FileChunkRequest { .. }
        | SecureFrame::FileChunkData { .. }
        | SecureFrame::FileHave { .. } => {
            return f_files::handle_files(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::ReplicaOffer { .. }
        | SecureFrame::ReplicaChunk { .. }
        | SecureFrame::ReplicaAck { .. } => {
            return f_replica::handle_replica(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::BuildChallenge { .. }
        | SecureFrame::BuildAttestResponse { .. }
        | SecureFrame::BuildManifestPush { .. }
        | SecureFrame::UpdateHint { .. } => {
            return f_attest::handle_attest(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::React { .. }
        | SecureFrame::Reply { .. }
        | SecureFrame::MsgEdit { .. }
        | SecureFrame::MsgDelete { .. }
        | SecureFrame::MsgPin { .. }
        | SecureFrame::Forward { .. }
        | SecureFrame::PresenceSet { .. }
        | SecureFrame::PresencePing { .. }
        | SecureFrame::Typing { .. }
        | SecureFrame::ProfileSet { .. }
        | SecureFrame::ProfileQuery { .. }
        | SecureFrame::ThreadCreate { .. }
        | SecureFrame::ThreadMsg { .. }
        | SecureFrame::MemberBan { .. }
        | SecureFrame::MemberTimeout { .. }
        | SecureFrame::ChannelCfg { .. }
        | SecureFrame::PollCreate { .. }
        | SecureFrame::PollVote { .. }
        | SecureFrame::EventUpsert { .. }
        | SecureFrame::EventInterest { .. }
        | SecureFrame::EmojiUpsert { .. } => {
            return f_social::handle_social(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::LocalCommunitySync { .. } | SecureFrame::LocalCommunityAck { .. } => {
            return f_local::handle_local(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::CommunityMemoryRequest { .. } | SecureFrame::CommunityMemorySync { .. } => {
            return f_memory::handle_memory(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
        SecureFrame::TunnelOffer { .. }
        | SecureFrame::TunnelAnswer { .. }
        | SecureFrame::TunnelData { .. } => {
            return f_tunnel::handle_tunnel(engine, peer_fp, peer_pubkey, peer_nick, frame).await;
        }
    }
    Ok(())
}
