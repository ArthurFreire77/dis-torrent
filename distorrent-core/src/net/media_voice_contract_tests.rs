use super::*;

#[test]
fn call_audio_state_survives_peer_hangup_and_is_cleared_on_full_hangup() {
    let media = VoiceMedia::new().expect("voice-core deve iniciar sem abrir dispositivos");

    media.set_muted("call-a", true);
    media.set_deafened("call-a", true);
    assert_eq!(
        media.inner.call_audio_state("call-a"),
        CallAudioState {
            muted: true,
            deafened: true,
        }
    );
    assert_eq!(
        media.inner.call_audio_state("call-b"),
        CallAudioState::default()
    );

    media.hangup_peer("call-a", "peer-a");
    assert_eq!(
        media.inner.call_audio_state("call-a"),
        CallAudioState {
            muted: true,
            deafened: true,
        },
        "um peer novo da mesma chamada ainda precisa herdar o estado"
    );

    media.hangup("call-a");
    assert_eq!(
        media.inner.call_audio_state("call-a"),
        CallAudioState::default()
    );
}

#[test]
fn inherited_audio_state_applies_to_new_mute_flag_and_inbox() {
    let hub = self::audio::hub();
    let inbox_id = hub.register_inbox();
    let muted = AtomicBool::new(false);

    apply_call_audio_state(
        CallAudioState {
            muted: true,
            deafened: true,
        },
        &muted,
        inbox_id,
    );
    assert!(muted.load(Ordering::SeqCst));
    assert!(hub.inbox_is_muted(inbox_id));

    hub.unregister_inbox(inbox_id);
    assert!(!hub.inbox_is_muted(inbox_id));
}

#[tokio::test(flavor = "current_thread")]
async fn video_purge_invalidates_and_aborts_only_the_old_capture() {
    let generation = AtomicU64::new(0);
    let vital_tasks: Vec<tokio::task::AbortHandle> = (0..2)
        .map(|_| tokio::spawn(std::future::pending::<()>()).abort_handle())
        .collect();
    let capture = tokio::spawn(std::future::pending::<()>());
    let capture_handle = capture.abort_handle();
    let video_task = Mutex::new(Some(capture.abort_handle()));

    assert_eq!(purge_video_task(&generation, &video_task), 1);
    tokio::task::yield_now().await;

    assert_eq!(generation.load(Ordering::SeqCst), 1);
    assert!(video_task.lock().unwrap().is_none());
    assert!(capture_handle.is_finished());
    assert!(
        vital_tasks.iter().all(|task| !task.is_finished()),
        "áudio e stats devem continuar vivos após a troca de fonte"
    );

    for task in vital_tasks {
        task.abort();
    }
}
