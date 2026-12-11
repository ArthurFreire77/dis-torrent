// Comandos Tauri: figurinhas. Imagem, vídeo e áudio ficam em <app_data>/stickers,
// sempre revalidados por magic bytes e teto de tamanho.
use super::*;
use base64::{engine::general_purpose, Engine as _};
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_VIDEO_BYTES: u64 = 8 * 1024 * 1024;
const MAX_AUDIO_BYTES: u64 = 2 * 1024 * 1024;
const MAX_STICKERS: usize = 200;
const MAX_NAME_CHARS: usize = 40;
const MAX_SOURCE_HASH_CHARS: usize = 128;
static STICKER_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct StickerView {
    pub id: String,
    pub name: String,
    pub image_ext: String,
    pub image_bytes: u64,
    pub audio_ext: String,
    pub audio_bytes: u64,
    pub animated: bool,
    pub audio: bool,
    #[serde(default)]
    pub video_audio: bool,
    pub favorite: bool,
    pub created_at: i64,
    pub source_hash: String,
}

#[derive(serde::Serialize)]
pub(crate) struct StickerData {
    pub image_b64: String,
    pub audio_b64: String,
}

fn stickers_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let base = app
        .path()
        .app_data_dir()
        .or_else(|_| app.path().app_local_data_dir())
        .map_err(|e| format!("pasta do app indisponível: {e}"))?;
    let dir = base.join("stickers");
    std::fs::create_dir_all(&dir).map_err(|e| format!("não foi possível criar {dir:?}: {e}"))?;
    Ok(dir)
}

fn index_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(stickers_dir(app)?.join("index.json"))
}

fn read_index(app: &AppHandle) -> Vec<StickerView> {
    let Ok(path) = index_path(app) else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<StickerView>>(&raw).unwrap_or_default()
}

fn write_index(app: &AppHandle, list: &[StickerView]) -> Result<(), String> {
    let dir = stickers_dir(app)?;
    let path = dir.join("index.json");
    let tmp = dir.join("index.json.tmp");
    let body = serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?;
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("índice: {e}"))?;
        f.write_all(&body).map_err(|e| format!("índice: {e}"))?;
    }
    std::fs::rename(&tmp, &path).map_err(|e| format!("índice: {e}"))?;
    Ok(())
}

fn sniff_media(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 12 {
        return None;
    }
    if bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some("png");
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("jpg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if mp4_tracks(bytes).is_some_and(|t| t.video) {
        return Some("mp4");
    }
    None
}

fn sniff_audio(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 12 {
        return None;
    }
    if &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        return Some("wav");
    }
    if &bytes[0..4] == b"OggS" {
        return Some("ogg");
    }
    if &bytes[0..4] == b"fLaC" {
        return Some("flac");
    }
    if &bytes[4..8] == b"ftyp" {
        return Some("m4a");
    }
    if &bytes[0..3] == b"ID3" {
        return Some("mp3");
    }
    if bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0 {
        return Some("mp3");
    }
    None
}

fn valid_media_ext(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "gif" | "webp" | "mp4")
}

fn valid_audio_ext(ext: &str) -> bool {
    matches!(ext, "wav" | "ogg" | "flac" | "m4a" | "mp3")
}

fn valid_id(id: &str) -> bool {
    !id.trim().is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
struct Mp4Tracks {
    video: bool,
    audio: bool,
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn walk_mp4(bytes: &[u8], start: usize, end: usize, depth: u8, tracks: &mut Mp4Tracks) -> bool {
    let mut at = start;
    while at + 8 <= end {
        let Some(size32) = be32(bytes, at) else {
            return false;
        };
        let (size, header) = if size32 == 1 {
            if at + 16 > end {
                return false;
            }
            let (Some(hi), Some(lo)) = (be32(bytes, at + 8), be32(bytes, at + 12)) else {
                return false;
            };
            let size64 = ((hi as u64) << 32) | lo as u64;
            if size64 > (end - at) as u64 {
                return false;
            }
            (size64 as usize, 16)
        } else if size32 == 0 {
            (end - at, 8)
        } else {
            (size32 as usize, 8)
        };
        if size < header || at + size > end {
            return false;
        }
        let box_end = at + size;
        let payload = at + header;
        if &bytes[at + 4..at + 8] == b"moov"
            || &bytes[at + 4..at + 8] == b"trak"
            || &bytes[at + 4..at + 8] == b"mdia"
        {
            if depth >= 6 || !walk_mp4(bytes, payload, box_end, depth + 1, tracks) {
                return false;
            }
        } else if &bytes[at + 4..at + 8] == b"hdlr" && payload + 12 <= box_end {
            let handler = &bytes[payload + 8..payload + 12];
            if handler == b"vide" {
                tracks.video = true;
            } else if handler == b"soun" {
                tracks.audio = true;
            }
        }
        at = box_end;
    }
    at == end
}

/** Lê as faixas reais do MP4: áudio renomeado não vira figurinha de vídeo. */
fn mp4_tracks(bytes: &[u8]) -> Option<Mp4Tracks> {
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return None;
    }
    let mut tracks = Mp4Tracks::default();
    if !walk_mp4(bytes, 0, bytes.len(), 0, &mut tracks) {
        return None;
    }
    Some(tracks)
}

fn is_animated(bytes: &[u8], ext: &str) -> bool {
    if ext == "gif" || ext == "mp4" {
        return true;
    }
    if ext == "webp" {
        return bytes.windows(4).any(|w| w == b"ANIM");
    }
    false
}

fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    let trimmed = cleaned.trim().to_string();
    if trimmed.is_empty() {
        "figurinha".to_string()
    } else {
        trimmed
    }
}

fn sanitize_source_hash(raw: &str) -> String {
    let value = raw.trim();
    if value.is_empty() || value.len() > MAX_SOURCE_HASH_CHARS {
        return String::new();
    }
    if !value.chars().all(|c| c.is_ascii_hexdigit() || c == ':') {
        return String::new();
    }
    value.to_ascii_lowercase()
}

fn b64_exceeds(input: &str, max_bytes: u64) -> bool {
    let max_chars = ((max_bytes as usize + 2) / 3) * 4;
    if input.len() > max_chars {
        return true;
    }
    if input.is_empty() || input.len() % 4 != 0 {
        return false;
    }
    let padding = if input.ends_with("==") {
        2
    } else if input.ends_with('=') {
        1
    } else {
        0
    };
    (input.len() / 4 * 3).saturating_sub(padding) as u64 > max_bytes
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[tauri::command]
pub(crate) fn sticker_list(app: AppHandle) -> Result<Vec<StickerView>, String> {
    let dir = stickers_dir(&app)?;
    let mut list = read_index(&app);
    let mut changed = false;
    list.retain_mut(|s| {
        if !valid_id(&s.id) || !valid_media_ext(&s.image_ext) {
            changed = true;
            return false;
        }
        if !dir.join(format!("{}.{}", s.id, s.image_ext)).is_file() {
            changed = true;
            return false;
        }
        if s.audio
            && (!valid_audio_ext(&s.audio_ext)
                || !dir
                    .join(format!("{}-audio.{}", s.id, s.audio_ext))
                    .is_file())
        {
            s.audio = false;
            s.audio_ext.clear();
            s.audio_bytes = 0;
            changed = true;
        }
        true
    });
    if changed {
        let _ = write_index(&app, &list);
    }
    Ok(list)
}

#[tauri::command]
pub(crate) fn sticker_save(
    app: AppHandle,
    name: String,
    image_b64: String,
    audio_b64: Option<String>,
    favorite: Option<bool>,
    source_hash: Option<String>,
) -> Result<StickerView, String> {
    if b64_exceeds(&image_b64, MAX_VIDEO_BYTES) {
        return Err("mídia codificada acima do limite de 8 MB".into());
    }
    let image = general_purpose::STANDARD
        .decode(image_b64.as_bytes())
        .map_err(|_| "mídia não está em base64 válido".to_string())?;
    if image.is_empty() {
        return Err("mídia vazia".into());
    }
    let Some(image_ext) = sniff_media(&image) else {
        return Err(
            "formato de mídia não reconhecido — use PNG, JPG, GIF, WebP ou MP4 com vídeo".into(),
        );
    };
    let media_max = if image_ext == "mp4" {
        MAX_VIDEO_BYTES
    } else {
        MAX_IMAGE_BYTES
    };
    if image.len() as u64 > media_max {
        return Err(if image_ext == "mp4" {
            "vídeo acima do limite de 8 MB".into()
        } else {
            "imagem acima do limite de 4 MB".into()
        });
    }
    let video_audio = image_ext == "mp4" && mp4_tracks(&image).is_some_and(|t| t.audio);

    let audio = match audio_b64.as_deref() {
        Some(raw) if !raw.is_empty() => {
            if b64_exceeds(raw, MAX_AUDIO_BYTES) {
                return Err("áudio codificado acima do limite de 2 MB".into());
            }
            let bytes = general_purpose::STANDARD
                .decode(raw.as_bytes())
                .map_err(|_| "áudio não está em base64 válido".to_string())?;
            if bytes.is_empty() || bytes.len() as u64 > MAX_AUDIO_BYTES {
                return Err("áudio vazio ou acima de 2 MB".into());
            }
            let Some(ext) = sniff_audio(&bytes) else {
                return Err(
                    "formato de áudio não reconhecido — use MP3, OGG, WAV, FLAC ou M4A".into(),
                );
            };
            Some((ext, bytes))
        }
        _ => None,
    };

    let dir = stickers_dir(&app)?;
    let mut list = read_index(&app);
    let hash = sanitize_source_hash(source_hash.as_deref().unwrap_or(""));
    if !hash.is_empty() {
        if let Some(idx) = list.iter().position(|s| s.source_hash == hash) {
            if favorite == Some(true) && !list[idx].favorite {
                list[idx].favorite = true;
                write_index(&app, &list)?;
            }
            return Ok(list[idx].clone());
        }
    }
    if list.len() >= MAX_STICKERS {
        return Err(format!(
            "limite de {MAX_STICKERS} figurinhas — apague alguma antes"
        ));
    }

    let id = format!(
        "stk-{}-{}",
        now_ms(),
        STICKER_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let image_path = dir.join(format!("{id}.{image_ext}"));
    {
        let mut f =
            std::fs::File::create(&image_path).map_err(|e| format!("gravar figurinha: {e}"))?;
        f.write_all(&image)
            .map_err(|e| format!("gravar figurinha: {e}"))?;
    }
    let mut audio_ext = String::new();
    let mut audio_bytes = 0u64;
    let mut audio_path: Option<PathBuf> = None;
    if let Some((ext, bytes)) = audio {
        let path = dir.join(format!("{id}-audio.{ext}"));
        let written = (|| -> Result<(), String> {
            let mut f = std::fs::File::create(&path).map_err(|e| format!("gravar áudio: {e}"))?;
            f.write_all(&bytes)
                .map_err(|e| format!("gravar áudio: {e}"))?;
            Ok(())
        })();
        if let Err(e) = written {
            let _ = std::fs::remove_file(&image_path);
            return Err(e);
        }
        audio_ext = ext.to_string();
        audio_bytes = bytes.len() as u64;
        audio_path = Some(path);
    }

    let view = StickerView {
        id,
        name: sanitize_name(&name),
        image_ext: image_ext.to_string(),
        image_bytes: image.len() as u64,
        audio_ext,
        audio_bytes,
        animated: is_animated(&image, image_ext),
        audio: audio_path.is_some(),
        video_audio,
        favorite: favorite.unwrap_or(false),
        created_at: now_ms(),
        source_hash: hash,
    };
    list.push(view.clone());
    if let Err(e) = write_index(&app, &list) {
        let _ = std::fs::remove_file(&image_path);
        if let Some(path) = audio_path {
            let _ = std::fs::remove_file(path);
        }
        return Err(e);
    }
    Ok(view)
}

#[tauri::command]
pub(crate) fn sticker_favorite(app: AppHandle, id: String, favorite: bool) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("id de figurinha inválido".into());
    }
    let mut list = read_index(&app);
    let found = list
        .iter_mut()
        .find(|s| s.id == id)
        .ok_or_else(|| "figurinha não existe mais".to_string())?;
    found.favorite = favorite;
    write_index(&app, &list)
}

#[tauri::command]
pub(crate) fn sticker_delete(app: AppHandle, id: String) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("id de figurinha inválido".into());
    }
    let dir = stickers_dir(&app)?;
    let mut list = read_index(&app);
    if let Some(pos) = list.iter().position(|s| s.id == id) {
        let sticker = list.remove(pos);
        let _ = std::fs::remove_file(dir.join(format!("{}.{}", sticker.id, sticker.image_ext)));
        if sticker.audio && valid_audio_ext(&sticker.audio_ext) {
            let _ = std::fs::remove_file(
                dir.join(format!("{}-audio.{}", sticker.id, sticker.audio_ext)),
            );
        }
        write_index(&app, &list)?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn sticker_read(app: AppHandle, id: String) -> Result<StickerData, String> {
    if !valid_id(&id) {
        return Err("id de figurinha inválido".into());
    }
    let dir = stickers_dir(&app)?;
    let list = read_index(&app);
    let meta = list
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| "figurinha não existe mais".to_string())?;
    if !valid_media_ext(&meta.image_ext) {
        return Err("figurinha com formato inválido".into());
    }
    let image = std::fs::read(dir.join(format!("{}.{}", meta.id, meta.image_ext)))
        .map_err(|e| format!("ler figurinha: {e}"))?;
    if image.len() as u64 > MAX_VIDEO_BYTES {
        return Err("mídia da figurinha acima do limite".into());
    }
    let audio = if meta.audio && valid_audio_ext(&meta.audio_ext) {
        let bytes = std::fs::read(dir.join(format!("{}-audio.{}", meta.id, meta.audio_ext)))
            .map_err(|e| format!("ler áudio da figurinha: {e}"))?;
        if bytes.len() as u64 > MAX_AUDIO_BYTES {
            return Err("áudio da figurinha acima do limite".into());
        }
        general_purpose::STANDARD.encode(&bytes)
    } else {
        String::new()
    };
    Ok(StickerData {
        image_b64: general_purpose::STANDARD.encode(&image),
        audio_b64: audio,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png() -> Vec<u8> {
        let mut v = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
        v.extend_from_slice(&[0; 16]);
        v
    }

    fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut v = ((8 + payload.len()) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(payload);
        v
    }

    fn mp4_with(handler: &[u8; 4]) -> Vec<u8> {
        let mut ftyp = mp4_box(b"ftyp", b"isomisom");
        let mut hdlr_payload = vec![0u8; 8];
        hdlr_payload.extend_from_slice(handler);
        hdlr_payload.extend_from_slice(&[0u8; 12]);
        let hdlr = mp4_box(b"hdlr", &hdlr_payload);
        let mdia = mp4_box(b"mdia", &hdlr);
        let trak = mp4_box(b"trak", &mdia);
        let moov = mp4_box(b"moov", &trak);
        ftyp.extend_from_slice(&moov);
        ftyp
    }

    fn mp4_with_tracks(handlers: &[&[u8; 4]]) -> Vec<u8> {
        let mut moov_payload = Vec::new();
        for handler in handlers {
            let mut hdlr_payload = vec![0u8; 8];
            hdlr_payload.extend_from_slice(*handler);
            hdlr_payload.extend_from_slice(&[0u8; 12]);
            let hdlr = mp4_box(b"hdlr", &hdlr_payload);
            let mdia = mp4_box(b"mdia", &hdlr);
            moov_payload.extend_from_slice(&mp4_box(b"trak", &mdia));
        }
        let mut out = mp4_box(b"ftyp", b"isomisom");
        out.extend_from_slice(&mp4_box(b"moov", &moov_payload));
        out
    }

    #[test]
    fn magic_bytes_reconhecem_imagens_e_mp4_com_video() {
        assert_eq!(sniff_media(&png()), Some("png"));
        let mut jpg = vec![0xff, 0xd8, 0xff];
        jpg.extend_from_slice(&[0; 16]);
        assert_eq!(sniff_media(&jpg), Some("jpg"));
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[0; 16]);
        assert_eq!(sniff_media(&gif), Some("gif"));
        assert!(is_animated(&gif, "gif"));
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&[0; 4]);
        webp.extend_from_slice(b"WEBP");
        webp.extend_from_slice(b"ANIM");
        webp.extend_from_slice(&[0; 8]);
        assert_eq!(sniff_media(&webp), Some("webp"));
        assert!(is_animated(&webp, "webp"));

        let video = mp4_with(b"vide");
        assert_eq!(sniff_media(&video), Some("mp4"));
        assert!(is_animated(&video, "mp4"));
        let tracks = mp4_tracks(&video).expect("mp4 válido");
        assert!(tracks.video);
        assert!(!tracks.audio);
    }

    #[test]
    fn mp4_so_audio_nao_vira_figurinha() {
        let audio = mp4_with(b"soun");
        assert_eq!(sniff_media(&audio), None);
        assert_eq!(
            mp4_tracks(&audio).map(|t| (t.video, t.audio)),
            Some((false, true))
        );
    }

    #[test]
    fn mp4_sem_estrutura_valida_e_recusado() {
        let mut fake = mp4_with(b"vide");
        fake.extend_from_slice(&[0, 0, 0, 3, b'j', b'u', b'n', b'k']);
        assert_eq!(mp4_tracks(&fake), None);
        assert_eq!(sniff_media(&fake), None);
        let mut ftyp_only = b"\0\0\0\x10ftypisom".to_vec();
        ftyp_only.extend_from_slice(&[0; 16]);
        assert_eq!(sniff_media(&ftyp_only), None);
    }

    #[test]
    fn executavel_renomeado_nao_vira_figurinha() {
        let mut exe = b"MZ".to_vec();
        exe.extend_from_slice(&[0; 64]);
        assert!(sniff_media(&exe).is_none());
        assert!(sniff_media(b"#!/bin/sh\necho oi\n").is_none());
        assert!(sniff_media(b"").is_none());
    }

    #[test]
    fn nome_e_id_sao_limpos() {
        assert_eq!(sanitize_name("  gatinho  "), "gatinho");
        assert_eq!(sanitize_name("\u{7}\u{1}"), "figurinha");
        assert!(sanitize_name(&"x".repeat(200)).chars().count() <= MAX_NAME_CHARS);
        assert!(valid_id("stk-1700000000000-1"));
        assert!(!valid_id("../../etc/passwd"));
        assert!(!valid_id("stk 1"));
        assert!(!valid_id(""));
    }

    #[test]
    fn base64_acima_do_teto_e_cortado_antes_da_decodificacao() {
        let encoded = general_purpose::STANDARD.encode(vec![0u8; MAX_IMAGE_BYTES as usize + 1]);
        assert!(b64_exceeds(&encoded, MAX_IMAGE_BYTES));
        let within = general_purpose::STANDARD.encode(vec![0u8; MAX_IMAGE_BYTES as usize]);
        assert!(!b64_exceeds(&within, MAX_IMAGE_BYTES));

        let big_video = general_purpose::STANDARD.encode(vec![0u8; MAX_VIDEO_BYTES as usize + 1]);
        assert!(b64_exceeds(&big_video, MAX_VIDEO_BYTES));
    }

    #[test]
    fn source_hash_aceita_apenas_hex_e_dois_pontos() {
        assert_eq!(sanitize_source_hash("AABB:CCDD"), "aabb:ccdd");
        assert_eq!(sanitize_source_hash("../../x"), "");
        assert_eq!(
            sanitize_source_hash(&"a".repeat(MAX_SOURCE_HASH_CHARS + 1)),
            ""
        );
    }

    #[test]
    fn audio_reconhece_magic_bytes() {
        let mut mp3 = b"ID3".to_vec();
        mp3.extend_from_slice(&[0; 16]);
        assert_eq!(sniff_audio(&mp3), Some("mp3"));
        assert_eq!(sniff_audio(b"MZ"), None);
    }

    #[test]
    fn mp4_com_video_e_audio_detecta_as_duas_faixas() {
        let com_som = mp4_with_tracks(&[b"vide", b"soun"]);
        let tracks = mp4_tracks(&com_som).expect("mp4 valido");
        assert!(tracks.video);
        assert!(tracks.audio);
        assert_eq!(sniff_media(&com_som), Some("mp4"));

        let sem_som = mp4_with_tracks(&[b"vide"]);
        let tracks = mp4_tracks(&sem_som).expect("mp4 valido");
        assert!(tracks.video);
        assert!(!tracks.audio);

        let mut moov_no_fim = mp4_box(b"ftyp", b"isomisom");
        moov_no_fim.extend_from_slice(&mp4_box(b"mdat", &[0u8; 32]));
        moov_no_fim.extend_from_slice(&com_som[16..]);
        let tracks = mp4_tracks(&moov_no_fim).expect("mp4 valido");
        assert!(tracks.video);
        assert!(tracks.audio);
    }
}
