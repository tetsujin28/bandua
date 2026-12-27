//! Traductions des rapports et messages du moteur (fr, en, es).
//! Les clés manquantes retombent sur le français.

pub fn tr(lang: &str, key: &str) -> &'static str {
    let l = match lang {
        "en" => 1,
        "es" => 2,
        _ => 0,
    };
    let row: [&'static str; 3] = match key {
        "report_title" => ["RAPPORT DE DÉCHARGEMENT", "OFFLOAD REPORT", "INFORME DE VOLCADO"],
        "log_title" => ["rapport de déchargement", "offload report", "informe de volcado"],
        "verified" => ["VÉRIFIÉ", "VERIFIED", "VERIFICADO"],
        "errors" => ["ERREURS", "ERRORS", "ERRORES"],
        "cancelled" => ["ANNULÉ", "CANCELLED", "CANCELADO"],
        "status" => ["Statut", "Status", "Estado"],
        "folder" => ["Dossier", "Folder", "Carpeta"],
        "project" => ["Projet", "Project", "Proyecto"],
        "day" => ["Jour de tournage", "Shoot day", "Día de rodaje"],
        "camera" => ["Caméra", "Camera", "Cámara"],
        "card" => ["Carte", "Card", "Tarjeta"],
        "operator" => ["Opérateur", "Operator", "Operador"],
        "notes" => ["Notes", "Notes", "Notas"],
        "source" => ["Source", "Source", "Origen"],
        "destination" => ["Destination", "Destination", "Destino"],
        "algorithm" => ["Algorithme", "Algorithm", "Algoritmo"],
        "start" => ["Début", "Start", "Inicio"],
        "end" => ["Fin", "End", "Fin"],
        "duration" => ["Durée", "Duration", "Duración"],
        "volume" => ["Volume", "Volume", "Volumen"],
        "clips" => ["Clips", "Clips", "Clips"],
        "verification" => ["Vérification", "Verification", "Verificación"],
        "result" => ["Résultat", "Result", "Resultado"],
        "machine" => ["Machine", "Machine", "Equipo"],
        "files" => ["fichiers", "files", "archivos"],
        "files_col" => ["FICHIERS", "FILES", "ARCHIVOS"],
        "file_col" => ["FICHIER", "FILE", "ARCHIVO"],
        "bytes_col" => ["OCTETS", "BYTES", "BYTES"],
        "clip_col" => ["CLIP", "CLIP", "CLIP"],
        "type_col" => ["TYPE", "TYPE", "TIPO"],
        "size_col" => ["TAILLE", "SIZE", "TAMAÑO"],
        "status_col" => ["STATUT", "STATUS", "ESTADO"],
        "kind_folder" => ["Dossier", "Folder", "Carpeta"],
        "kind_file" => ["Fichier", "File", "Archivo"],
        "ok" => ["OK", "OK", "OK"],
        "error" => ["ERREUR", "ERROR", "ERROR"],
        "different" => ["DIFFÉRENT", "MISMATCH", "DIFERENTE"],
        "ok_err" => ["{ok} OK, {err} en erreur", "{ok} OK, {err} failed", "{ok} OK, {err} con error"],
        "ok_err_short" => ["{ok} OK / {err} erreur(s)", "{ok} OK / {err} error(s)", "{ok} OK / {err} error(es)"],
        "files_in_error" => ["FICHIERS EN ERREUR", "FAILED FILES", "ARCHIVOS CON ERROR"],
        "no_clips" => [
            "Aucun clip vidéo reconnu : voir le log pour la liste des fichiers.",
            "No video clip recognised: see the log for the file list.",
            "Ningún clip de vídeo reconocido: ver el log para la lista de archivos.",
        ],
        "not_processed" => [
            "{n} fichier(s) non traités (annulation)",
            "{n} file(s) not processed (cancelled)",
            "{n} archivo(s) sin procesar (cancelado)",
        ],
        "footer" => [
            "MHL et log complets dans le dossier de destination",
            "Full MHL and log in the destination folder",
            "MHL y log completos en la carpeta de destino",
        ],
        "disclaimer_short" => [
            "Logiciel fourni « en l'état », sans garantie. Vérifiez vos copies avant de formater un support.",
            "Software provided \"as is\", without warranty. Check your copies before formatting any media.",
            "Software proporcionado \"tal cual\", sin garantía. Compruebe sus copias antes de formatear un soporte.",
        ],
        "page" => ["Page", "Page", "Página"],
        // messages du moteur
        "msg_summary" => [
            "{card} : {n} fichiers, {size} ({brand}), {d} destination(s)",
            "{card}: {n} files, {size} ({brand}), {d} destination(s)",
            "{card}: {n} archivos, {size} ({brand}), {d} destino(s)",
        ],
        "msg_done" => [
            "Terminé : {n} fichiers vérifiés en {s} s ({r} Mo/s)",
            "Done: {n} files verified in {s} s ({r} MB/s)",
            "Terminado: {n} archivos verificados en {s} s ({r} MB/s)",
        ],
        "msg_cancelled" => ["Déchargement annulé", "Offload cancelled", "Volcado cancelado"],
        "msg_done_errors" => [
            "Terminé avec {n} erreur(s)",
            "Finished with {n} error(s)",
            "Terminado con {n} error(es)",
        ],
        "msg_fail" => ["ÉCHEC", "FAILED", "FALLO"],
        "err_no_dest" => ["Aucune destination choisie", "No destination selected", "Ningún destino seleccionado"],
        "err_src" => ["Source introuvable : {p}", "Source not found: {p}", "Origen no encontrado: {p}"],
        "err_empty" => [
            "Aucun fichier à copier dans {p} : mauvais dossier, ou carte vide ou illisible",
            "No file to copy in {p}: wrong folder, or empty or unreadable card",
            "Ningún archivo que copiar en {p}: carpeta equivocada, o tarjeta vacía o ilegible",
        ],
        "msg_interrupted" => [
            "Un déchargement précédent de cette carte semble avoir été interrompu dans {p} (fichiers .bandua-part, aucun MHL). Bandua n'y touche pas : contrôlez ce dossier avant de le supprimer.",
            "An earlier offload of this card seems to have been interrupted in {p} (.bandua-part files, no MHL). Bandua leaves it untouched: check this folder before deleting it.",
            "Un volcado anterior de esta tarjeta parece haberse interrumpido en {p} (archivos .bandua-part, sin MHL). Bandua no lo toca: comprueba esta carpeta antes de borrarla.",
        ],
        "msg_checking" => [
            "Reprise : cette carte a déjà été déchargée sur {p}. Relecture de {n} copie(s) avant de copier le reste.",
            "Resuming: this card was already offloaded to {p}. Reading back {n} copy(ies) before copying the rest.",
            "Reanudación: esta tarjeta ya se volcó en {p}. Releyendo {n} copia(s) antes de copiar el resto.",
        ],
        "msg_damaged" => [
            "Copie abîmée, elle ne correspond plus à son MHL : {p}. Elle sera mise de côté (.HASH_ERREUR), puis recopiée depuis la carte.",
            "Damaged copy, it no longer matches its MHL: {p}. It will be set aside (.HASH_ERREUR), then copied again from the card.",
            "Copia dañada, ya no coincide con su MHL: {p}. Se apartará (.HASH_ERREUR) y luego se copiará de nuevo desde la tarjeta.",
        ],
        "damaged_title" => ["À contrôler", "To check", "A comprobar"],
        "damaged_line" => [
            "{n} copie(s) abîmée(s) trouvée(s) avant la copie. Contrôlez ce disque, son câble et son boîtier.",
            "{n} damaged copy(ies) found before copying. Check this drive, its cable and its enclosure.",
            "{n} copia(s) dañada(s) encontrada(s) antes de copiar. Comprueba este disco, su cable y su caja.",
        ],
        "damaged_repaired" => ["recopiée et vérifiée", "copied again and verified", "copiada de nuevo y verificada"],
        "damaged_not_repaired" => ["non remplacée", "not replaced", "no reemplazada"],
        "msg_reports_failed" => [
            "Fichiers copiés et vérifiés, mais au moins un rapport n'a pas pu être écrit",
            "Files copied and verified, but at least one report could not be written",
            "Archivos copiados y verificados, pero al menos un informe no se pudo escribir",
        ],
        "step_existing" => [
            "Relecture des copies déjà présentes sur {p}",
            "Read-back of the copies already on {p}",
            "Relectura de las copias ya presentes en {p}",
        ],
        "err_dest" => ["Destination introuvable : {p}", "Destination not found: {p}", "Destino no encontrado: {p}"],
        "err_dest_in_src" => [
            "La destination est à l'intérieur de la source : {p}",
            "The destination is inside the source: {p}",
            "El destino está dentro del origen: {p}",
        ],
        "err_space" => [
            "Espace insuffisant sur {p} : {free} libres pour {need} à copier",
            "Not enough space on {p}: {free} free for {need} to copy",
            "Espacio insuficiente en {p}: {free} libres para {need} a copiar",
        ],
        "err_create" => ["Création de {p} impossible : {e}", "Cannot create {p}: {e}", "No se puede crear {p}: {e}"],
        "err_report" => ["Rapport non écrit dans {p} : {e}", "Report not written in {p}: {e}", "Informe no escrito en {p}: {e}"],
        "err_hash" => [
            "hash différent sur au moins une destination",
            "hash mismatch on at least one destination",
            "hash diferente en al menos un destino",
        ],
        // contrôles de fiabilité (V0.2)
        "checks" => ["Contrôles", "Checks", "Controles"],
        "chk_uncached" => [
            "copies relues sur le disque (cache système contourné)",
            "copies re-read from disk (system cache bypassed)",
            "copias releídas del disco (caché del sistema evitada)",
        ],
        "chk_cached" => [
            "copies relues via le cache système (contournement impossible sur ce volume)",
            "copies re-read through the system cache (bypass unavailable on this volume)",
            "copias releídas a través de la caché del sistema (no se pudo evitar en este volumen)",
        ],
        "chk_reread" => ["carte lue deux fois", "card read twice", "tarjeta leída dos veces"],
        "chk_single" => ["carte lue une fois", "card read once", "tarjeta leída una vez"],
        "chk_watch" => [
            "source surveillée pendant la copie",
            "source monitored during the copy",
            "origen vigilado durante la copia",
        ],
        "src_changes" => [
            "SOURCE MODIFIÉE PENDANT LE DÉCHARGEMENT",
            "SOURCE CHANGED DURING THE OFFLOAD",
            "ORIGEN MODIFICADO DURANTE EL VOLCADO",
        ],
        "chg_added" => [
            "fichier apparu sur la carte pendant la copie, non copié : {p}",
            "file appeared on the card during the copy, not copied: {p}",
            "archivo aparecido en la tarjeta durante la copia, no copiado: {p}",
        ],
        "chg_removed" => [
            "fichier disparu de la carte après sa copie : {p}",
            "file disappeared from the card after its copy: {p}",
            "archivo desaparecido de la tarjeta tras su copia: {p}",
        ],
        "chg_modified" => [
            "fichier modifié sur la carte après sa copie : {p}",
            "file modified on the card after its copy: {p}",
            "archivo modificado en la tarjeta tras su copia: {p}",
        ],
        "chg_unreadable" => [
            "carte illisible en fin de déchargement : {e}",
            "card unreadable at the end of the offload: {e}",
            "tarjeta ilegible al final del volcado: {e}",
        ],
        "err_src_changed" => [
            "la source a changé pendant la copie (taille ou date)",
            "the source changed during the copy (size or date)",
            "el origen cambió durante la copia (tamaño o fecha)",
        ],
        "err_src_unstable" => [
            "les deux lectures de la carte diffèrent : lecteur, câble ou carte défaillant",
            "the two reads of the card differ: faulty reader, cable or card",
            "las dos lecturas de la tarjeta difieren: lector, cable o tarjeta defectuoso",
        ],
        "err_src_reread" => [
            "seconde lecture de la carte impossible",
            "second read of the card failed",
            "segunda lectura de la tarjeta imposible",
        ],
        "err_short" => [
            "fichier plus court que prévu ({got} octets sur {exp})",
            "file shorter than expected ({got} of {exp} bytes)",
            "archivo más corto de lo previsto ({got} de {exp} bytes)",
        ],
        "err_long" => [
            "fichier plus long que prévu ({exp} octets attendus)",
            "file longer than expected ({exp} bytes expected)",
            "archivo más largo de lo previsto ({exp} bytes esperados)",
        ],
        "msg_src_changed" => [
            "La carte a changé pendant le déchargement ({n} changement(s)) : ne la formatez pas, relancez-la",
            "The card changed during the offload ({n} change(s)): do not format it, run it again",
            "La tarjeta cambió durante el volcado ({n} cambio(s)): no la formatee, vuelva a lanzarla",
        ],
        "msg_cached_warn" => [
            "Attention : sur au moins une destination, la relecture n'a pas pu contourner le cache système",
            "Warning: on at least one destination, the re-read could not bypass the system cache",
            "Atención: en al menos un destino, la relectura no pudo evitar la caché del sistema",
        ],
        // re-vérification
        "reading" => ["lecture", "read", "lectura"],
        "err_missing" => ["fichier introuvable", "file not found", "archivo no encontrado"],
        "err_hash_changed" => [
            "hash différent du MHL : le fichier a changé ou s'est abîmé",
            "hash differs from the MHL: the file has changed or is damaged",
            "hash diferente del MHL: el archivo ha cambiado o está dañado",
        ],
        "err_mhl_empty" => ["Aucun fichier listé dans {p}", "No file listed in {p}", "Ningún archivo en {p}"],
        "msg_reverify" => [
            "Re-vérification de {p} : {n} fichiers, {size}",
            "Re-verifying {p}: {n} files, {size}",
            "Reverificando {p}: {n} archivos, {size}",
        ],
        "msg_reverify_ok" => [
            "{n} fichiers re-vérifiés, tous identiques au MHL",
            "{n} files re-verified, all identical to the MHL",
            "{n} archivos reverificados, todos idénticos al MHL",
        ],
        "msg_reverify_err" => [
            "Re-vérification terminée avec {n} erreur(s)",
            "Re-verification finished with {n} error(s)",
            "Reverificación terminada con {n} error(es)",
        ],
        "msg_reverify_cancelled" => ["Re-vérification annulée", "Re-verification cancelled", "Reverificación cancelada"],
        "msg_extra" => [
            "fichier absent du MHL, non vérifié : {p}",
            "file not in the MHL, not verified: {p}",
            "archivo ausente del MHL, no verificado: {p}",
        ],
        "rv_title" => ["RE-VÉRIFICATION", "RE-VERIFICATION", "REVERIFICACIÓN"],
        "rv_intact" => ["INTACT", "INTACT", "INTACTO"],
        "rv_result" => [
            "{ok} identiques, {m} manquant(s), {d} abîmé(s)",
            "{ok} identical, {m} missing, {d} damaged",
            "{ok} idénticos, {m} faltan, {d} dañado(s)",
        ],
        "rv_all_ok" => [
            "Tous les fichiers sont identiques au MHL",
            "Every file is identical to the MHL",
            "Todos los archivos son idénticos al MHL",
        ],
        "rv_extra_title" => [
            "FICHIERS ABSENTS DU MHL",
            "FILES NOT IN THE MHL",
            "ARCHIVOS AUSENTES DEL MHL",
        ],
        "rv_missing" => ["manquant", "missing", "falta"],
        "rv_damaged" => ["abîmé (hash différent)", "damaged (hash mismatch)", "dañado (hash diferente)"],
        "rv_not_verified" => ["non vérifié", "not verified", "no verificado"],
        "chk_rv_uncached" => [
            "fichiers relus sur le disque (cache système contourné)",
            "files re-read from disk (system cache bypassed)",
            "archivos releídos del disco (caché del sistema evitada)",
        ],
        "chk_rv_cached" => [
            "fichiers relus via le cache système (contournement impossible sur ce volume)",
            "files re-read through the system cache (bypass unavailable on this volume)",
            "archivos releídos a través de la caché del sistema (no se pudo evitar en este volumen)",
        ],
        "steps" => ["Étapes", "Steps", "Etapas"],
        "msg_complete" => [
            "Carte déjà déchargée dans {p} : {s} fichier(s) déjà copié(s), relu(s) et intact(s), {c} à copier",
            "Card already offloaded to {p}: {s} file(s) already copied, read back and intact, {c} to copy",
            "Tarjeta ya volcada en {p}: {s} archivo(s) ya copiado(s), releído(s) e intacto(s), {c} por copiar",
        ],
        "msg_complete_new" => [
            "La carte n'est pas encore sur ce disque : copie complète dans {p}",
            "The card is not on this drive yet: full copy to {p}",
            "La tarjeta aún no está en este disco: copia completa en {p}",
        ],
        "completion" => [
            "Dossier complété : {c} fichier(s) ajouté(s), {s} déjà présent(s), relu(s) et intact(s)",
            "Folder completed: {c} file(s) added, {s} already there, read back and intact",
            "Carpeta completada: {c} archivo(s) añadido(s), {s} ya presente(s), releído(s) e intacto(s)",
        ],
        "completion_short" => ["Complément", "Completion", "Complemento"],
        "prev_log" => ["Log précédent", "Previous log", "Log anterior"],
        "step_copy" => ["Copie de la carte", "Card copy", "Copia de la tarjeta"],
        "step_sync" => ["Écriture sur les disques", "Writing to drives", "Escritura en los discos"],
        "step_verify" => ["Relecture de {p}", "Read-back of {p}", "Relectura de {p}"],
        "step_reread" => ["Seconde lecture de la carte", "Second read of the card", "Segunda lectura de la tarjeta"],
        "msg_extra_more" => ["… et {n} autre(s)", "… and {n} more", "… y {n} más"],
        _ => ["?", "?", "?"],
    };
    row[l]
}

/// Remplace des {clés} dans une chaîne traduite.
pub fn fill(s: &str, vars: &[(&str, String)]) -> String {
    let mut o = s.to_string();
    for (k, v) in vars {
        o = o.replace(&format!("{{{k}}}"), v);
    }
    o
}

/// Format de date selon la langue.
pub fn date_fmt(lang: &str) -> &'static str {
    match lang {
        "en" => "%Y-%m-%d %H:%M:%S",
        _ => "%d/%m/%Y %H:%M:%S",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les {clés} d'un texte, triées
    fn placeholders(s: &str) -> Vec<String> {
        let mut v = vec![];
        let mut rest = s;
        while let Some(a) = rest.find('{') {
            match rest[a + 1..].find('}') {
                Some(b) => {
                    v.push(rest[a + 1..a + 1 + b].to_string());
                    rest = &rest[a + 2 + b..];
                }
                None => break,
            }
        }
        v.sort();
        v
    }

    /// Toutes les clés déclarées dans ce fichier
    fn declared_keys() -> Vec<String> {
        include_str!("i18n.rs")
            .lines()
            .filter_map(|l| {
                let t = l.trim_start();
                let rest = t.strip_prefix('"')?;
                let end = rest.find('"')?;
                rest[end + 1..].trim_start().starts_with("=> [").then(|| rest[..end].to_string())
            })
            .collect()
    }

    /// Les trois langues de chaque texte du moteur : présentes, avec les mêmes
    /// {clés}, et sans tiret cadratin
    #[test]
    fn engine_texts_complete() {
        let keys = declared_keys();
        assert!(keys.len() > 50, "{}", keys.len());
        for k in &keys {
            let fr = tr("fr", k);
            for lg in ["fr", "en", "es"] {
                let t = tr(lg, k);
                assert!(!t.trim().is_empty() && t != "?", "{k} ({lg}) vide");
                assert!(!t.contains('\u{2014}'), "{k} ({lg}) : tiret cadratin");
                assert_eq!(placeholders(t), placeholders(fr), "{k} ({lg}) : clés différentes");
            }
        }
    }

    /// Chaque texte demandé par le moteur existe bien
    #[test]
    fn engine_texts_used_exist() {
        let sources = [
            include_str!("lib.rs"),
            include_str!("pipeline.rs"),
            include_str!("report.rs"),
            include_str!("bin/cli.rs"),
        ];
        let keys = declared_keys();
        let mut n = 0;
        for src in sources {
            let mut rest = src;
            while let Some(a) = rest.find("tr(") {
                let before = rest[..a].chars().last();
                rest = &rest[a + 3..];
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                // tr(langue, "clé")
                let call = &rest[..rest.find(')').unwrap_or(0)];
                let Some(q) = call.find(", \"") else { continue };
                let lit = &call[q + 3..];
                let Some(e) = lit.find('"') else { continue };
                let key = &lit[..e];
                assert!(keys.iter().any(|k| k == key), "texte inconnu : {key}");
                n += 1;
            }
        }
        assert!(n > 30, "{n}");
    }

    /// Interface (ui/i18n.js) : les mêmes clés en français, anglais et
    /// espagnol, avec les mêmes {clés}, et sans tiret cadratin
    #[test]
    fn ui_texts_complete() {
        let js = include_str!("../../ui/i18n.js");
        let langs = ["fr", "en", "es"];
        let tables: Vec<Vec<(String, String)>> = langs.iter().map(|l| ui_table(js, l)).collect();
        assert!(tables[0].len() > 50, "{}", tables[0].len());
        let keys = |t: &Vec<(String, String)>| {
            let mut k: Vec<String> = t.iter().map(|(k, _)| k.clone()).collect();
            k.sort();
            k
        };
        for (i, l) in langs.iter().enumerate() {
            assert_eq!(keys(&tables[i]), keys(&tables[0]), "interface : clés de « {l} » différentes du français");
            for (k, v) in &tables[i] {
                assert!(!v.contains('\u{2014}'), "interface {k} ({l}) : tiret cadratin");
                let fr = &tables[0].iter().find(|(kk, _)| kk == k).unwrap().1;
                assert_eq!(placeholders(v), placeholders(fr), "interface {k} ({l}) : clés différentes");
            }
        }
    }

    /// Lit la table d'une langue de ui/i18n.js : (clé, texte brut de la valeur)
    fn ui_table(js: &str, lang: &str) -> Vec<(String, String)> {
        let start = js.find(&format!("\n  {lang}: {{")).unwrap_or_else(|| panic!("langue {lang} absente")) + lang.len() + 6;
        let b = js.as_bytes();
        let mut out = vec![];
        let mut i = start;
        let mut depth = 1; // dans l'objet de la langue
        let mut ident = String::new();
        let mut key: Option<String> = None;
        let mut value = String::new();
        while i < b.len() && depth > 0 {
            let c = b[i] as char;
            if c == '"' || c == '\'' || c == '`' {
                // chaîne : jusqu'au guillemet fermant, échappements compris
                let q = b[i];
                let mut j = i + 1;
                while j < b.len() && b[j] != q {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                if key.is_some() {
                    value.push_str(&js[i + 1..j]);
                }
                i = j + 1;
                continue;
            }
            match c {
                '{' | '[' | '(' => depth += 1,
                '}' | ']' | ')' => depth -= 1,
                ',' if depth == 1 => {
                    if let Some(k) = key.take() {
                        out.push((k, std::mem::take(&mut value)));
                    }
                }
                ':' if depth == 1 && key.is_none() && !ident.is_empty() => key = Some(std::mem::take(&mut ident)),
                c if depth == 1 && key.is_none() && (c.is_alphanumeric() || c == '_') => ident.push(c),
                c if depth == 1 && key.is_none() && !c.is_whitespace() => ident.clear(),
                _ => {}
            }
            if c.is_whitespace() && key.is_none() && depth == 1 && !ident.is_empty() {
                // un identifiant ne contient pas d'espace : on attend le « : »
            }
            i += c.len_utf8();
        }
        if let Some(k) = key.take() {
            out.push((k, value));
        }
        out
    }
}
