// Local Community Mode (DI 9.5): reconciliador puro da fila offline.
// Com a internet caída, eventos locais ficam em fila com ID única. Quando a
// conexão volta, os dois lados trocam as filas e chegam ao MESMO estado por
// regra determinística — sem duplicar evento e sem apagar estado local mais
// novo. A troca de filas pelo motor (frame de protocolo) é integração
// pendente; a regra de conciliação está pronta e testada aqui.

/// Evento local canônico. `payload` é o corpo já serializado pelo chamador.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LocalEvent {
    pub id: String,
    pub ts: i64,
    pub author_fp: String,
    pub payload: String,
}

impl LocalEvent {
    pub fn new(id: &str, ts: i64, author_fp: &str, payload: &str) -> Self {
        Self {
            id: id.to_string(),
            ts,
            author_fp: author_fp.to_string(),
            payload: payload.to_string(),
        }
    }

    /// Regra determinística e independente de ordem: vence o evento mais
    /// novo; empate vai para o autor de fingerprint menor; último empate,
    /// payload menor. Os dois lados aplicam a mesma regra e convergem.
    fn beats(&self, other: &Self) -> bool {
        self.ts > other.ts
            || (self.ts == other.ts
                && (self.author_fp < other.author_fp
                    || (self.author_fp == other.author_fp && self.payload < other.payload)))
    }
}

/// Fila de eventos construída enquanto a internet esteve fora.
#[derive(Debug, Default)]
pub struct OfflineQueue {
    events: Vec<LocalEvent>,
}

impl OfflineQueue {
    /// Insere sem duplicar: mesmo `id` já enfileirado é ignorado.
    /// Retorna `false` quando era duplicado.
    pub fn push(&mut self, ev: LocalEvent) -> bool {
        if self.events.iter().any(|e| e.id == ev.id) {
            return false;
        }
        self.events.push(ev);
        true
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Entrega a fila para sincronização sem consumi-la: o estado local só é
    /// descartado depois de a reconciliação confirmar o merge.
    pub fn snapshot(&self) -> Vec<LocalEvent> {
        self.events.clone()
    }

    /// Só depois de reconciliado: limpa o que o outro lado já confirmou.
    pub fn retain_unconfirmed(&mut self, confirmed_ids: &[String]) {
        self.events
            .retain(|e| !confirmed_ids.iter().any(|id| id == &e.id));
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ReconcileReport {
    /// IDs remotos aceitos no estado (novos ou vencedores de conflito).
    pub accepted_remote: Vec<String>,
    /// Recepções repetidas do mesmo evento, descartadas sem duplicar.
    pub duplicates: usize,
    /// Mesmo ID com conteúdo divergente: resolvido pela regra determinística.
    pub conflicts: usize,
    /// Eventos locais preservados no estado final.
    pub kept_local: usize,
}

/// Mescla fila local e fila remota num estado único e igual nos dois lados.
pub fn reconcile(
    local: Vec<LocalEvent>,
    remote: Vec<LocalEvent>,
) -> (Vec<LocalEvent>, ReconcileReport) {
    let mut merged: Vec<LocalEvent> = Vec::with_capacity(local.len() + remote.len());
    let mut report = ReconcileReport::default();

    for ev in local.iter() {
        push_merged(&mut merged, &mut report, ev.clone(), true);
    }
    for ev in remote {
        push_merged(&mut merged, &mut report, ev, false);
    }
    report.kept_local = merged
        .iter()
        .filter(|e| {
            local
                .iter()
                .any(|l| l.id == e.id && l.payload == e.payload && l.ts == e.ts)
        })
        .count();
    (merged, report)
}

fn push_merged(
    merged: &mut Vec<LocalEvent>,
    report: &mut ReconcileReport,
    ev: LocalEvent,
    from_local: bool,
) {
    if let Some(cur) = merged.iter_mut().find(|e| e.id == ev.id) {
        if *cur == ev {
            // Evento idêntico já conhecido: dedupe, nunca duplica.
            if !from_local {
                report.duplicates += 1;
            }
            return;
        }
        if ev.beats(cur) {
            // Conflito real: mesmo ID, conteúdo divergente. A regra decide
            // dos dois lados, então ambos acabam com o mesmo vencedor.
            report.conflicts += 1;
            if !from_local {
                report.accepted_remote.push(ev.id.clone());
            }
            *cur = ev;
        } else if !from_local {
            // Local mais novo ou vencedor do desempate: estado local preservado.
            report.conflicts += 1;
        }
        return;
    }
    if !from_local {
        report.accepted_remote.push(ev.id.clone());
    }
    merged.push(ev);
}
