// Metodos de crate::storage::Store: meta. Irmao de social.rs (mesma impl, mesmo tipo).

use super::*;

impl crate::storage::Store {
    fn meta_load(&self, msg_id: &str) -> Result<Option<MsgMetaView>, String> {
        let conn = self.locked();
        let r = conn
            .query_row(
                "SELECT msg_id, conv_id, reply_to, forwarded_from, edited_body, edited_at,
                        deleted, pinned, pinned_by, mentioned
                 FROM msg_meta WHERE msg_id=?1",
                params![msg_id],
                |r| {
                    Ok(MsgMetaView {
                        msg_id: r.get(0)?,
                        conv_id: r.get(1)?,
                        reply_to: r.get(2)?,
                        forwarded_from: r.get(3)?,
                        edited_body: r.get(4)?,
                        edited_at: r.get(5)?,
                        deleted: r.get::<_, i64>(6)? != 0,
                        pinned: r.get::<_, i64>(7)? != 0,
                        pinned_by: r.get(8)?,
                        mentioned: r.get::<_, i64>(9)? != 0,
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(r)
    }

    pub fn msg_meta(&self, msg_id: &str) -> Result<Option<MsgMetaView>, String> {
        self.meta_load(msg_id)
    }

    pub fn msg_meta_bulk(&self, msg_ids: &[String]) -> Result<Vec<MsgMetaView>, String> {
        let mut out = Vec::new();
        for id in msg_ids {
            if let Some(m) = self.meta_load(id)? {
                out.push(m);
            }
        }
        Ok(out)
    }

    pub fn msg_set_reply(&self, msg_id: &str, conv_id: &str, reply_to: &str) -> Result<(), String> {
        let conn = self.locked();
        conn.execute(
            "INSERT INTO msg_meta (msg_id, conv_id, reply_to) VALUES (?1,?2,?3)
             ON CONFLICT(msg_id) DO UPDATE SET reply_to=excluded.reply_to",
            params![msg_id, conv_id, reply_to],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn msg_set_forward(&self, msg_id: &str, conv_id: &str, from: &str) -> Result<(), String> {
        let conn = self.locked();
        conn.execute(
            "INSERT INTO msg_meta (msg_id, conv_id, forwarded_from) VALUES (?1,?2,?3)
             ON CONFLICT(msg_id) DO UPDATE SET forwarded_from=excluded.forwarded_from",
            params![msg_id, conv_id, from],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn msg_set_mentioned(&self, msg_id: &str, conv_id: &str, on: bool) -> Result<(), String> {
        let conn = self.locked();
        conn.execute(
            "INSERT INTO msg_meta (msg_id, conv_id, mentioned) VALUES (?1,?2,?3)
             ON CONFLICT(msg_id) DO UPDATE SET mentioned=excluded.mentioned",
            params![msg_id, conv_id, on as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn msg_edit(&self, msg_id: &str, conv_id: &str, body: &str) -> Result<(), String> {
        let conn = self.locked();
        conn.execute(
            "INSERT INTO msg_meta (msg_id, conv_id, edited_body, edited_at) VALUES (?1,?2,?3,?4)
             ON CONFLICT(msg_id) DO UPDATE SET edited_body=excluded.edited_body, edited_at=excluded.edited_at",
            params![msg_id, conv_id, body, crate::identity::now_ms()],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn msg_delete(&self, msg_id: &str, conv_id: &str) -> Result<(), String> {
        let conn = self.locked();
        conn.execute(
            "INSERT INTO msg_meta (msg_id, conv_id, deleted) VALUES (?1,?2,1)
             ON CONFLICT(msg_id) DO UPDATE SET deleted=1",
            params![msg_id, conv_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn effective_body(&self, msg_id: &str, original: &str) -> Result<String, String> {
        Ok(match self.meta_load(msg_id)? {
            Some(m) if !m.edited_body.is_empty() => m.edited_body,
            _ => original.to_string(),
        })
    }

    pub fn msg_pin(
        &self,
        msg_id: &str,
        conv_id: &str,
        pinned: bool,
        by_fp: &str,
    ) -> Result<(), String> {
        let conn = self.locked();
        conn.execute(
            "INSERT INTO msg_meta (msg_id, conv_id, pinned, pinned_at, pinned_by) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(msg_id) DO UPDATE SET pinned=excluded.pinned, pinned_at=excluded.pinned_at, pinned_by=excluded.pinned_by",
            params![msg_id, conv_id, pinned as i64, crate::identity::now_ms(), by_fp],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Consome uma das três mensagens iniciais. Devolve `true` quando a
    /// mensagem pode sair AGORA e `false` quando o limite daquela direção já
    /// estourou. `INSERT ... WHERE used < limite` é atômico no SQLite, então
    /// duas abas/dispositivos não conseguem passar de três ao mesmo tempo.
    pub fn dm_intro_take(
        &self,
        conv_id: &str,
        author_fp: &str,
        limit: i64,
    ) -> Result<bool, String> {
        let conn = self.locked();
        let changed = conn
            .execute(
                "INSERT INTO dm_intro (conv_id, author_fp, used, updated_at)
                 VALUES (?1,?2,1,?3)
                 ON CONFLICT(conv_id, author_fp) DO UPDATE SET
                   used = dm_intro.used + 1,
                   updated_at = excluded.updated_at
                 WHERE dm_intro.used < ?4",
                params![conv_id, author_fp, crate::identity::now_ms(), limit],
            )
            .map_err(|e| e.to_string())?;
        Ok(changed > 0)
    }

    pub fn dm_intro_used(&self, conv_id: &str, author_fp: &str) -> Result<i64, String> {
        let conn = self.locked();
        Ok(conn
            .query_row(
                "SELECT used FROM dm_intro WHERE conv_id=?1 AND author_fp=?2",
                params![conv_id, author_fp],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .unwrap_or(0))
    }

    /// Estado que a UI precisa para não prometer o que o motor vai recusar.
    pub fn dm_intro_state(
        &self,
        conv_id: &str,
        peer_fp: &str,
        my_fp: &str,
    ) -> Result<IntroState, String> {
        let is_friend = matches!(
            self.get_friend(peer_fp).ok().flatten(),
            Some((_, s)) if s == "accepted"
        );
        let used = if is_friend {
            0
        } else {
            self.dm_intro_used(conv_id, my_fp)?
        };
        let limit = crate::social::DM_INTRO_LIMIT;
        Ok(IntroState {
            used,
            limit,
            is_friend,
            remaining: if is_friend {
                limit
            } else {
                (limit - used).max(0)
            },
        })
    }

    /// Devolve o crédito consumido por uma mensagem que NÃO chegou a existir
    /// (duplicata/rejeição). Sem isso, reconexão ou retry queimava o limite.
    pub fn dm_intro_refund(&self, conv_id: &str, author_fp: &str) -> Result<(), String> {
        let conn = self.locked();
        conn.execute(
            "UPDATE dm_intro SET used = MAX(used - 1, 0), updated_at=?3
              WHERE conv_id=?1 AND author_fp=?2",
            params![conv_id, author_fp, crate::identity::now_ms()],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Zera o crédito quando a amizade é aceita: o histórico fica, mas a
    /// conversa deixa de ser "introdução".
    pub fn dm_intro_reset(&self, conv_id: &str) -> Result<(), String> {
        self.locked()
            .execute("DELETE FROM dm_intro WHERE conv_id=?1", params![conv_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

// ==================== Community Memory (DI Parte 13) ====================
// Criação EXPLÍCITA: nada aqui deriva item de mensagem. O backend é a
// autoridade de permissão; a UI só espelha o que o core recusar/aceitar.

use crate::net::engine::NetworkEngine;
use crate::protocol::{CommunityMemoryItemWire, CommunityMemoryTombstoneWire};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryTombstone {
    pub id: String,
    pub deleted_at: i64,
    pub deleted_by: String,
    pub version: u32,
    pub public: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryRevision {
    pub version: u32,
    pub title: String,
    pub body: String,
    pub category: String,
    pub links: Vec<String>,
    pub edited_by: String,
    pub edited_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryItem {
    pub id: String,
    pub community_id: String,
    pub title: String,
    pub body: String,
    pub category: String,
    pub links: Vec<String>,
    pub author_fp: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub version: u32,
    pub public: bool,
    pub history: Vec<MemoryRevision>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MemoryPage {
    pub items: Vec<MemoryItem>,
    pub next_cursor_ts: Option<i64>,
    pub next_cursor_id: String,
    pub total: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct MemoryDoc {
    schema: u32,
    items: Vec<MemoryItem>,
    /// Lápides impedem que um item apagado volte por sync antigo.
    #[serde(default)]
    deleted: Vec<MemoryTombstone>,
}

const MEMORY_KV_PREFIX: &str = "community_memory:";
const MEMORY_SCHEMA: u32 = 1;
const MEMORY_MAX_ITEMS: usize = 200;
const MEMORY_MAX_TITLE: usize = 120;
const MEMORY_MAX_BODY: usize = 8_000;
const MEMORY_MAX_CATEGORY: usize = 40;
const MEMORY_MAX_LINKS: usize = 16;
const MEMORY_MAX_HISTORY: usize = 20;
const MEMORY_MAX_TOMBSTONES: usize = 500;
const MEMORY_MAX_DOC_BYTES: usize = 512 * 1024;
const MEMORY_FORBIDDEN: [&str; 4] = ["<script", "</script", "<iframe", "javascript:"];

/// Remove sequências executáveis (case-insensitive) sem alterar a caixa do resto.
fn memory_strip_forbidden(raw: &str) -> String {
    let mut s = raw.to_string();
    loop {
        let low = s.to_ascii_lowercase();
        let mut hit: Option<(usize, usize)> = None;
        for pat in MEMORY_FORBIDDEN {
            if let Some(pos) = low.find(pat) {
                let end = pos + pat.len();
                if hit.map_or(true, |(a, _)| pos < a) {
                    hit = Some((pos, end));
                }
            }
        }
        match hit {
            Some((a, b)) => s.replace_range(a..b, ""),
            None => return s,
        }
    }
}

fn memory_sanitize_multiline(raw: &str) -> String {
    memory_strip_forbidden(raw)
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect::<String>()
        .trim()
        .to_string()
}

fn memory_sanitize_line(raw: &str) -> String {
    memory_strip_forbidden(raw)
        .chars()
        .filter(|c| !c.is_control() && *c != '<' && *c != '>')
        .collect::<String>()
        .trim()
        .to_string()
}

fn memory_new_id() -> String {
    let mut buf = [0u8; 8];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut buf);
    format!("mem_{}", hex::encode(buf))
}

impl NetworkEngine {
    fn memory_key(community_id: &str) -> String {
        format!("{MEMORY_KV_PREFIX}{community_id}")
    }

    /// KV corrompido entra como documento vazio: o app não derruba e a próxima
    /// escrita válida substitui o lixo.
    fn memory_doc_load(&self, community_id: &str) -> MemoryDoc {
        let mut doc = match self.store.kv_get(&Self::memory_key(community_id)) {
            Some(raw) => serde_json::from_str::<MemoryDoc>(&raw).unwrap_or_default(),
            None => MemoryDoc::default(),
        };
        if doc.schema != MEMORY_SCHEMA {
            doc = MemoryDoc::default();
        }
        doc.schema = MEMORY_SCHEMA;
        doc.items
            .retain(|it| Self::memory_shape_ok(community_id, it));
        doc.deleted.retain(|t| {
            !t.id.is_empty()
                && t.id.len() <= 64
                && t.version >= 1
                && t.deleted_at > 0
                && t.deleted_by.len() <= 128
        });
        let mut seen_tomb = std::collections::HashSet::new();
        doc.deleted.retain(|t| seen_tomb.insert(t.id.clone()));
        let tombstones: std::collections::HashMap<String, u32> = doc
            .deleted
            .iter()
            .map(|t| (t.id.clone(), t.version))
            .collect();
        doc.items
            .retain(|it| tombstones.get(&it.id).map_or(true, |v| it.version > *v));
        let live: std::collections::HashSet<String> =
            doc.items.iter().map(|i| i.id.clone()).collect();
        doc.deleted.retain(|t| !live.contains(&t.id));
        doc.deleted.truncate(MEMORY_MAX_TOMBSTONES);
        let ids: std::collections::HashSet<String> =
            doc.items.iter().map(|i| i.id.clone()).collect();
        let mut seen = std::collections::HashSet::new();
        doc.items.retain(|it| seen.insert(it.id.clone()));
        for it in &mut doc.items {
            it.links.retain(|l| ids.contains(l) && l != &it.id);
            it.links.dedup();
            it.history.truncate(MEMORY_MAX_HISTORY);
        }
        doc
    }

    fn memory_shape_ok(community_id: &str, it: &MemoryItem) -> bool {
        !it.id.is_empty()
            && it.community_id == community_id
            && !it.title.trim().is_empty()
            && it.version >= 1
            && it.title.chars().count() <= MEMORY_MAX_TITLE
            && it.body.chars().count() <= MEMORY_MAX_BODY
            && it.category.chars().count() <= MEMORY_MAX_CATEGORY
    }

    fn memory_doc_store(&self, community_id: &str, doc: &MemoryDoc) -> Result<(), String> {
        let raw = serde_json::to_string(doc).map_err(|e| format!("serializar memória: {e}"))?;
        if raw.len() > MEMORY_MAX_DOC_BYTES {
            return Err("limite de memória da comunidade atingido".into());
        }
        self.store
            .kv_set(&Self::memory_key(community_id), &raw)
            .map_err(|e| e.to_string())
    }

    pub(crate) fn memory_item_wire(it: &MemoryItem) -> CommunityMemoryItemWire {
        CommunityMemoryItemWire {
            id: it.id.clone(),
            community_id: it.community_id.clone(),
            title: it.title.clone(),
            body: it.body.clone(),
            category: it.category.clone(),
            links: it.links.clone(),
            author_fp: it.author_fp.clone(),
            created_at: it.created_at,
            updated_at: it.updated_at,
            version: it.version,
            public: it.public,
        }
    }

    fn memory_item_from_wire(w: &CommunityMemoryItemWire) -> MemoryItem {
        MemoryItem {
            id: w.id.clone(),
            community_id: w.community_id.clone(),
            title: w.title.clone(),
            body: w.body.clone(),
            category: w.category.clone(),
            links: w.links.clone(),
            author_fp: w.author_fp.clone(),
            created_at: w.created_at,
            updated_at: w.updated_at,
            version: w.version,
            public: w.public,
            history: Vec::new(),
        }
    }

    pub(crate) fn memory_tombstone_wire(t: &MemoryTombstone) -> CommunityMemoryTombstoneWire {
        CommunityMemoryTombstoneWire {
            id: t.id.clone(),
            deleted_at: t.deleted_at,
            deleted_by: t.deleted_by.clone(),
            version: t.version,
            public: t.public,
        }
    }

    fn memory_tombstone_from_wire(w: &CommunityMemoryTombstoneWire) -> MemoryTombstone {
        MemoryTombstone {
            id: w.id.clone(),
            deleted_at: w.deleted_at,
            deleted_by: w.deleted_by.clone(),
            version: w.version,
            public: w.public,
        }
    }

    fn memory_revision_of(it: &MemoryItem) -> MemoryRevision {
        MemoryRevision {
            version: it.version,
            title: it.title.clone(),
            body: it.body.clone(),
            category: it.category.clone(),
            links: it.links.clone(),
            edited_by: it.author_fp.clone(),
            edited_at: it.updated_at,
        }
    }

    /// Estado visível para um membro; usado pelo pedido de sync ao reconectar.
    pub(crate) fn memory_snapshot_for(
        &self,
        community_id: &str,
        viewer_fp: &str,
    ) -> Result<
        (
            Vec<CommunityMemoryItemWire>,
            Vec<CommunityMemoryTombstoneWire>,
        ),
        String,
    > {
        if !self.memory_is_member(community_id, viewer_fp) {
            return Err("sem permissão para ler a memória da comunidade".into());
        }
        let doc = self.memory_doc_load(community_id);
        let manager = self.memory_can_manage(community_id, viewer_fp);
        let items = doc
            .items
            .iter()
            .filter(|it| self.memory_can_read(community_id, viewer_fp, it))
            .map(Self::memory_item_wire)
            .collect();
        let tombstones = doc
            .deleted
            .iter()
            .filter(|t| manager || t.public)
            .map(Self::memory_tombstone_wire)
            .collect();
        Ok((items, tombstones))
    }

    /// Aplica itens/tombstones de um manager remoto. Determinístico: vence
    /// versão, depois updated_at, depois o autor lexicograficamente. O estado
    /// perdedor entra no histórico local em vez de sumir.
    pub(crate) fn memory_apply_remote(
        &self,
        community_id: &str,
        sender_fp: &str,
        viewer_fp: &str,
        items: &[CommunityMemoryItemWire],
        tombstones: &[CommunityMemoryTombstoneWire],
    ) -> Result<usize, String> {
        if !self.memory_can_manage(community_id, sender_fp) {
            return Err("remetente sem permissão para sincronizar a memória".into());
        }
        if !self.memory_is_member(community_id, viewer_fp) {
            return Err("sem vínculo com a comunidade".into());
        }
        let mut doc = self.memory_doc_load(community_id);
        let mut changed = 0usize;

        for w in tombstones {
            let t = Self::memory_tombstone_from_wire(w);
            if t.id.is_empty() || t.id.len() > 64 || t.version == 0 || t.deleted_at <= 0 {
                continue;
            }
            match doc.deleted.iter_mut().find(|x| x.id == t.id) {
                Some(cur) if t.version > cur.version => {
                    *cur = t.clone();
                    changed += 1;
                }
                None => {
                    doc.deleted.push(t.clone());
                    changed += 1;
                }
                _ => {}
            }
            if let Some(pos) = doc.items.iter().position(|it| it.id == t.id) {
                let it = &doc.items[pos];
                if t.version > it.version
                    || (t.version == it.version && t.deleted_at >= it.updated_at)
                {
                    doc.items.remove(pos);
                    changed += 1;
                }
            }
        }
        doc.deleted
            .sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at).then(a.id.cmp(&b.id)));
        doc.deleted.truncate(MEMORY_MAX_TOMBSTONES);

        for w in items {
            if w.community_id != community_id {
                continue;
            }
            let incoming = Self::memory_item_from_wire(w);
            if !Self::memory_shape_ok(community_id, &incoming) {
                continue;
            }
            if !self.memory_can_read(community_id, viewer_fp, &incoming) {
                continue;
            }
            if let Some(t) = doc.deleted.iter().find(|t| t.id == incoming.id) {
                if t.version >= incoming.version {
                    continue;
                }
            }
            match doc.items.iter().position(|it| it.id == incoming.id) {
                None => {
                    doc.items.push(incoming);
                    changed += 1;
                }
                Some(pos) => {
                    let local = doc.items[pos].clone();
                    let local_wins = incoming.version < local.version
                        || (incoming.version == local.version
                            && (incoming.updated_at < local.updated_at
                                || (incoming.updated_at == local.updated_at
                                    && incoming.author_fp > local.author_fp)));
                    if local_wins {
                        let rev = Self::memory_revision_of(&incoming);
                        if !local
                            .history
                            .iter()
                            .any(|r| r.version == rev.version && r.edited_at == rev.edited_at)
                        {
                            doc.items[pos].history.insert(0, rev);
                            doc.items[pos].history.truncate(MEMORY_MAX_HISTORY);
                            changed += 1;
                        }
                    } else {
                        let mut merged = incoming;
                        let mut hist = local.history.clone();
                        hist.insert(0, Self::memory_revision_of(&local));
                        hist.truncate(MEMORY_MAX_HISTORY);
                        merged.history = hist;
                        doc.items[pos] = merged;
                        changed += 1;
                    }
                }
            }
        }

        let ids: std::collections::HashSet<String> =
            doc.items.iter().map(|i| i.id.clone()).collect();
        for it in &mut doc.items {
            it.links.retain(|l| ids.contains(l) && l != &it.id);
            it.links.dedup();
        }
        if changed > 0 {
            doc.schema = MEMORY_SCHEMA;
            self.memory_doc_store(community_id, &doc)?;
        }
        Ok(changed)
    }

    pub(crate) fn memory_peer_can_manage(&self, community_id: &str, fp: &str) -> bool {
        self.memory_can_manage(community_id, fp)
    }

    pub(crate) fn memory_item_visible_to(
        &self,
        community_id: &str,
        viewer_fp: &str,
        item: &MemoryItem,
    ) -> bool {
        self.memory_can_read(community_id, viewer_fp, item)
    }

    fn memory_can_manage(&self, community_id: &str, actor_fp: &str) -> bool {
        match self.store.get_community(community_id) {
            Ok(Some(comm)) => comm.2 == actor_fp || self.is_moderator(community_id, actor_fp),
            _ => false,
        }
    }

    fn memory_is_member(&self, community_id: &str, fp: &str) -> bool {
        self.store
            .list_members(community_id)
            .map(|ms| ms.iter().any(|(m, _, _)| m == fp))
            .unwrap_or(false)
    }

    fn memory_can_read(&self, community_id: &str, actor_fp: &str, it: &MemoryItem) -> bool {
        if self.memory_can_manage(community_id, actor_fp) {
            return true;
        }
        if !self.memory_is_member(community_id, actor_fp) {
            return false;
        }
        it.public || it.author_fp == actor_fp
    }

    /// Cria (item_id vazio) ou edita explicitamente um item. Só dono/moderador.
    #[allow(clippy::too_many_arguments)]
    pub fn memory_item_save(
        &self,
        community_id: &str,
        actor_fp: &str,
        item_id: &str,
        title: &str,
        body: &str,
        category: &str,
        links: &[String],
        is_public: bool,
    ) -> Result<MemoryItem, String> {
        if actor_fp.trim().is_empty() {
            return Err("identidade necessária".into());
        }
        if !self
            .store
            .get_community(community_id)
            .map(|c| c.is_some())
            .unwrap_or(false)
        {
            return Err("comunidade não encontrada".into());
        }
        if !self.memory_can_manage(community_id, actor_fp) {
            return Err("sem permissão para gerenciar a memória da comunidade".into());
        }
        let title = memory_sanitize_line(title);
        let category = memory_sanitize_line(category);
        let body = memory_sanitize_multiline(body);
        if title.is_empty() {
            return Err("título obrigatório".into());
        }
        if title.chars().count() > MEMORY_MAX_TITLE {
            return Err(format!("título passa de {MEMORY_MAX_TITLE} caracteres"));
        }
        if body.chars().count() > MEMORY_MAX_BODY {
            return Err(format!("corpo passa de {MEMORY_MAX_BODY} caracteres"));
        }
        if category.chars().count() > MEMORY_MAX_CATEGORY {
            return Err(format!(
                "categoria passa de {MEMORY_MAX_CATEGORY} caracteres"
            ));
        }
        let mut doc = self.memory_doc_load(community_id);
        let mut seen_link = std::collections::HashSet::new();
        let links: Vec<String> = links
            .iter()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && seen_link.insert(l.clone()))
            .collect();
        if links.len() > MEMORY_MAX_LINKS {
            return Err(format!("máximo de {MEMORY_MAX_LINKS} links por item"));
        }
        let now = crate::identity::now_ms();
        let creating = item_id.trim().is_empty();
        let item = if creating {
            if doc.items.len() >= MEMORY_MAX_ITEMS {
                return Err(format!("limite de {MEMORY_MAX_ITEMS} itens por comunidade"));
            }
            let id = memory_new_id();
            if links.iter().any(|l| l == &id) {
                return Err("item não pode apontar para si mesmo".into());
            }
            for l in &links {
                if !doc.items.iter().any(|i| &i.id == l) {
                    return Err(format!("link para item inexistente: {l}"));
                }
            }
            MemoryItem {
                id,
                community_id: community_id.to_string(),
                title,
                body,
                category,
                links,
                author_fp: actor_fp.to_string(),
                created_at: now,
                updated_at: now,
                version: 1,
                public: is_public,
                history: vec![],
            }
        } else {
            let id = item_id.trim();
            let pos = doc
                .items
                .iter()
                .position(|i| i.id == id)
                .ok_or_else(|| "item não encontrado".to_string())?;
            if links.iter().any(|l| l == id) {
                return Err("item não pode apontar para si mesmo".into());
            }
            for l in &links {
                if !doc.items.iter().any(|i| &i.id == l) {
                    return Err(format!("link para item inexistente: {l}"));
                }
            }
            let mut it = doc.items.remove(pos);
            let prev = MemoryRevision {
                version: it.version,
                title: std::mem::take(&mut it.title),
                body: std::mem::take(&mut it.body),
                category: std::mem::take(&mut it.category),
                links: std::mem::take(&mut it.links),
                edited_by: actor_fp.to_string(),
                edited_at: it.updated_at,
            };
            it.title = title;
            it.body = body;
            it.category = category;
            it.links = links;
            it.updated_at = now;
            it.version += 1;
            it.public = is_public;
            it.history.insert(0, prev);
            it.history.truncate(MEMORY_MAX_HISTORY);
            it
        };
        doc.items.push(item.clone());
        doc.schema = MEMORY_SCHEMA;
        self.memory_doc_store(community_id, &doc)?;
        self.memory_broadcast_item(community_id, &item);
        Ok(item)
    }

    pub fn memory_item_delete(
        &self,
        community_id: &str,
        actor_fp: &str,
        item_id: &str,
    ) -> Result<(), String> {
        if !self
            .store
            .get_community(community_id)
            .map(|c| c.is_some())
            .unwrap_or(false)
        {
            return Err("comunidade não encontrada".into());
        }
        if !self.memory_can_manage(community_id, actor_fp) {
            return Err("sem permissão para gerenciar a memória da comunidade".into());
        }
        let mut doc = self.memory_doc_load(community_id);
        let Some(removido) = doc.items.iter().find(|i| i.id == item_id).cloned() else {
            return Err("item não encontrado".into());
        };
        doc.items.retain(|i| i.id != item_id);
        for it in &mut doc.items {
            it.links.retain(|l| l != item_id);
        }
        let tombstone = MemoryTombstone {
            id: removido.id.clone(),
            deleted_at: crate::identity::now_ms(),
            deleted_by: actor_fp.to_string(),
            version: removido.version.saturating_add(1),
            public: removido.public,
        };
        doc.deleted.push(tombstone.clone());
        doc.deleted
            .sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at).then(a.id.cmp(&b.id)));
        doc.deleted.truncate(MEMORY_MAX_TOMBSTONES);
        doc.schema = MEMORY_SCHEMA;
        self.memory_doc_store(community_id, &doc)?;
        self.memory_broadcast_tombstone(community_id, &tombstone);
        Ok(())
    }

    /// Lista com busca (título/corpo/categoria), filtro de categoria e cursor.
    /// Membro comum vê só itens públicos (e os próprios privados).
    #[allow(clippy::too_many_arguments)]
    pub fn memory_list(
        &self,
        community_id: &str,
        actor_fp: &str,
        q: &str,
        category: &str,
        cursor_ts: Option<i64>,
        cursor_id: &str,
        limit: usize,
    ) -> Result<MemoryPage, String> {
        if !self
            .store
            .get_community(community_id)
            .map(|c| c.is_some())
            .unwrap_or(false)
        {
            return Err("comunidade não encontrada".into());
        }
        if !self.memory_is_member(community_id, actor_fp) {
            return Err("sem permissão para ler a memória da comunidade".into());
        }
        let doc = self.memory_doc_load(community_id);
        let can_manage = self.memory_can_manage(community_id, actor_fp);
        let qn = memory_sanitize_line(q).to_lowercase();
        let cat = memory_sanitize_line(category).to_lowercase();
        let mut visible: Vec<MemoryItem> = doc
            .items
            .into_iter()
            .filter(|it| it.public || can_manage || it.author_fp == actor_fp)
            .filter(|it| {
                qn.is_empty()
                    || it.title.to_lowercase().contains(&qn)
                    || it.body.to_lowercase().contains(&qn)
                    || it.category.to_lowercase().contains(&qn)
            })
            .filter(|it| cat.is_empty() || it.category.to_lowercase() == cat)
            .collect();
        visible.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(b.id.cmp(&a.id)));
        let total = visible.len();
        let limit = limit.clamp(1, MEMORY_MAX_ITEMS);
        let start = match cursor_ts {
            Some(ts) => visible
                .iter()
                .position(|it| {
                    it.updated_at < ts || (it.updated_at == ts && it.id.as_str() < cursor_id)
                })
                .unwrap_or(total),
            None => 0,
        };
        let end = (start + limit).min(total);
        let page: Vec<MemoryItem> = visible[start..end].to_vec();
        // Cursor só existe se sobrou item depois desta página.
        let next = if end < total {
            page.last().map(|it| (it.updated_at, it.id.clone()))
        } else {
            None
        };
        Ok(MemoryPage {
            next_cursor_ts: next.as_ref().map(|(t, _)| *t),
            next_cursor_id: next.map(|(_, i)| i).unwrap_or_default(),
            items: page,
            total,
        })
    }

    pub fn memory_get(
        &self,
        community_id: &str,
        actor_fp: &str,
        item_id: &str,
    ) -> Result<MemoryItem, String> {
        if !self
            .store
            .get_community(community_id)
            .map(|c| c.is_some())
            .unwrap_or(false)
        {
            return Err("comunidade não encontrada".into());
        }
        let doc = self.memory_doc_load(community_id);
        let it = doc
            .items
            .into_iter()
            .find(|i| i.id == item_id)
            .ok_or_else(|| "item não encontrado".to_string())?;
        if !self.memory_can_read(community_id, actor_fp, &it) {
            return Err("sem permissão para ler este item".into());
        }
        Ok(it)
    }

    pub fn memory_history(
        &self,
        community_id: &str,
        actor_fp: &str,
        item_id: &str,
    ) -> Result<Vec<MemoryRevision>, String> {
        Ok(self.memory_get(community_id, actor_fp, item_id)?.history)
    }

    /// Categorias visíveis com contagem, ordenadas alfabeticamente.
    pub fn memory_categories(
        &self,
        community_id: &str,
        actor_fp: &str,
    ) -> Result<Vec<(String, usize)>, String> {
        let page = self.memory_list(community_id, actor_fp, "", "", None, "", MEMORY_MAX_ITEMS)?;
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for it in &page.items {
            let c = it.category.trim();
            if !c.is_empty() {
                *counts.entry(c.to_string()).or_insert(0) += 1;
            }
        }
        Ok(counts.into_iter().collect())
    }
}
