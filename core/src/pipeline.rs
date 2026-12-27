//! Copie à la chaîne, puis vérification en parallèle.
//!
//! 1. Copie : la carte est lue une seule fois. Chaque bloc lu est haché puis
//!    confié à un écrivain par destination, qui tourne dans son propre fil.
//!    La lecture de la carte, le hash et les écritures se font donc en même
//!    temps, d'un fichier à l'autre, sans attendre la fin de chaque fichier.
//!    Les fichiers sont écrits en `.bandua-part`.
//! 2. Une seule synchronisation complète par disque (F_FULLFSYNC sous macOS,
//!    syncfs sous Linux) au lieu d'une par fichier : c'était le goulot
//!    d'étranglement sur les séquences d'images (.ari, DNG…).
//! 3. Vérification : chaque disque de destination est relu sans cache, et la
//!    carte est relue une seconde fois (option), tous en parallèle. Deux
//!    destinations situées sur le même disque sont relues l'une après l'autre.
//! 4. Dès qu'un fichier a toutes ses vérifications, il est finalisé : contrôle
//!    de la source, renommage, ou `.HASH_ERREUR` si quoi que ce soit est douteux.

use super::*;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;

/// Nombre de tampons de 8 Mo en circulation pendant la copie.
const POOL: usize = 6;

/// Un bloc lu sur la carte, partagé entre les écrivains. Son tampon retourne
/// dans la réserve quand le dernier écrivain l'a utilisé.
struct Chunk {
    buf: Option<rawio::AlignedBuf>,
    len: usize,
    pool: Sender<rawio::AlignedBuf>,
}

impl Chunk {
    fn data(&self) -> &[u8] {
        &self.buf.as_ref().expect("tampon")[..self.len]
    }
}

impl Drop for Chunk {
    fn drop(&mut self) {
        if let Some(b) = self.buf.take() {
            let _ = self.pool.send(b);
        }
    }
}

enum WCmd {
    /// Nouveau fichier : index et chemin du `.bandua-part`
    Begin(usize, PathBuf),
    Data(Arc<Chunk>),
    /// Fin du fichier ; `false` si la lecture de la carte a échoué
    End(bool),
}

struct Written {
    file: usize,
    result: Result<(), String>,
}

/// Écrivain d'une destination. Renvoie le dernier fichier écrit avec succès,
/// qui sert à la synchronisation finale du disque.
fn writer(rx: Receiver<WCmd>, done: Sender<Written>) -> Option<PathBuf> {
    let mut cur: Option<(usize, PathBuf, Option<File>, Option<String>)> = None;
    let mut last_ok = None;
    for cmd in rx {
        match cmd {
            WCmd::Begin(i, p) => {
                let open = (|| -> Result<File, String> {
                    if let Some(parent) = p.parent() {
                        fs::create_dir_all(parent).map_err(|e| format!("dossier {} : {e}", parent.display()))?;
                    }
                    let f = OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(true)
                        .open(&p)
                        .map_err(|e| format!("création {} : {e}", p.display()))?;
                    rawio::prepare_write(&f);
                    Ok(f)
                })();
                cur = Some(match open {
                    Ok(f) => (i, p, Some(f), None),
                    Err(e) => (i, p, None, Some(e)),
                });
            }
            WCmd::Data(c) => {
                if let Some((_, p, Some(f), err)) = cur.as_mut() {
                    if err.is_none() {
                        if let Err(e) = f.write_all(c.data()) {
                            *err = Some(format!("écriture {} : {e}", p.display()));
                        }
                    }
                }
            }
            WCmd::End(ok) => {
                if let Some((i, p, f, mut err)) = cur.take() {
                    if ok && err.is_none() {
                        if let Some(f) = &f {
                            if let Err(e) = rawio::finish_file(f) {
                                err = Some(format!("synchronisation disque : {e}"));
                            }
                        }
                    }
                    drop(f);
                    let result = match (ok, err) {
                        (false, _) => Err(String::new()),
                        (true, Some(e)) => Err(e),
                        (true, None) => {
                            last_ok = Some(p.clone());
                            Ok(())
                        }
                    };
                    if result.is_err() {
                        let _ = fs::remove_file(&p);
                    }
                    let _ = done.send(Written { file: i, result });
                }
            }
        }
    }
    last_ok
}

/// Point d'injection des tests : appelé juste avant la seconde lecture d'un
/// fichier de la carte située sous le dossier indiqué.
#[cfg(test)]
pub(crate) type RereadHook = Option<(PathBuf, fn(&Path))>;
#[cfg(test)]
pub(crate) static BEFORE_REREAD: std::sync::Mutex<RereadHook> = std::sync::Mutex::new(None);

/// Ce qu'on relit : une destination (index) ou la carte.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Dest(usize),
    Card,
}

struct VMsg {
    file: usize,
    target: Target,
    result: Result<String, rawio::ReadError>,
    uncached: bool,
}

/// Bilan de la relecture des copies déjà présentes.
pub(crate) struct Existing {
    /// (destination, fichier) dont la copie ne correspond plus à son MHL
    pub bad: Vec<(usize, usize)>,
    pub cancelled: bool,
    /// Toutes les relectures ont contourné le cache du système
    pub uncached: bool,
    pub phases: Vec<PhaseTime>,
}

/// Complément d'un dossier : relit sur le disque les copies déjà présentes et les
/// compare au hash de leur MHL. Un fil par disque, comme pour la vérification.
/// `todo` : pour chaque destination, (index du fichier, chemin, hash attendu).
pub(crate) fn check_existing(
    job: &Job,
    files: &[FileEntry],
    todo: &[Vec<(usize, PathBuf, String)>],
    folder_name: &str,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Event),
) -> Existing {
    let mut out = Existing { bad: vec![], cancelled: false, uncached: true, phases: vec![] };
    let count: usize = todo.iter().map(Vec::len).sum();
    if count == 0 {
        return out;
    }
    let total: u64 = todo.iter().flatten().map(|(i, _, _)| files[*i].size).sum();
    emit(Event::Checking { total_files: count, total_bytes: total, folder_name: folder_name.into() });
    for (k, list) in todo.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
        let args = [("p", job.destinations[k].display().to_string()), ("n", list.len().to_string())];
        emit(Event::Log { level: "info".into(), message: fill(tr(&job.lang, "msg_checking"), &args) });
    }
    let mut groups: Vec<(String, Vec<usize>)> = vec![];
    for k in (0..todo.len()).filter(|&k| !todo[k].is_empty()) {
        let key = rawio::device_key(&job.destinations[k]);
        match groups.iter_mut().find(|(g, _)| *g == key) {
            Some((_, v)) => v.push(k),
            None => groups.push((key, vec![k])),
        }
    }
    let done = AtomicU64::new(0);
    let (tx, rx) = channel::<(usize, usize, bool, bool)>();
    let (ptx, prx) = channel::<(usize, PhaseTime)>();
    thread::scope(|scope| {
        for (_, dests) in groups {
            let (tx, ptx, done) = (tx.clone(), ptx.clone(), &done);
            scope.spawn(move || {
                let mut buf = rawio::AlignedBuf::new(BUF);
                for k in dests {
                    let t0 = Instant::now();
                    let mut bytes = 0;
                    for (i, path, want) in &todo[k] {
                        let size = files[*i].size;
                        let mut h = hash::Hasher::new(job.algo);
                        let mut unc = false;
                        let r = rawio::open_uncached(path).map_err(rawio::ReadError::Io).and_then(|(mut f, u)| {
                            unc = u;
                            rawio::read_sized(&mut f, size, &mut buf, |d| {
                                if cancel.load(Ordering::Relaxed) {
                                    return Err("annulé".into());
                                }
                                h.update(d);
                                done.fetch_add(d.len() as u64, Ordering::Relaxed);
                                Ok(())
                            })
                        });
                        if cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        bytes += size;
                        let _ = tx.send((k, *i, r.is_ok() && h.finish_hex() == *want, unc));
                    }
                    let target = job.destinations[k].display().to_string();
                    let _ = ptx.send((k, PhaseTime { step: "existing".into(), target, secs: t0.elapsed().as_secs_f64(), bytes }));
                }
            });
        }
        drop(tx);
        drop(ptx);
        let mut th = Throttle { last: Instant::now() };
        loop {
            match rx.recv_timeout(Duration::from_millis(80)) {
                Ok((k, i, ok, unc)) => {
                    out.uncached &= unc;
                    if !ok {
                        // signalée tout de suite, sans attendre la fin de la relecture
                        if let Some((_, path, _)) = todo[k].iter().find(|t| t.0 == i) {
                            let args = [("p", path.display().to_string())];
                            emit(Event::Log { level: "warn".into(), message: fill(tr(&job.lang, "msg_damaged"), &args) });
                        }
                        out.bad.push((k, i));
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if th.ready() {
                let v = done.load(Ordering::Relaxed);
                emit(Event::Progress { done: v, total, phase: Phase::Existing, file_index: 0, copied: 0, verified: v });
            }
        }
    });
    out.cancelled = cancel.load(Ordering::Relaxed);
    let mut ph: Vec<_> = prx.iter().collect();
    ph.sort_by_key(|(k, _)| *k);
    out.phases = ph.into_iter().map(|(_, p)| p).collect();
    out.bad.sort();
    out
}

/// Déchargement de tous les fichiers. Renvoie les résultats dans l'ordre des
/// fichiers, et `true` si l'opération a été annulée.
#[allow(clippy::too_many_arguments)]
pub(crate) fn offload_files(
    job: &Job,
    lg: &str,
    files: &[FileEntry],
    dest_dirs: &[PathBuf],
    need: &[Vec<bool>],
    known: &[Vec<Option<String>>],
    prior: Vec<Option<FileResult>>,
    total_bytes: u64,
    work: u64,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Event),
) -> (Vec<FileResult>, bool, Vec<PhaseTime>) {
    let n = files.len();
    let nd = dest_dirs.len();
    let parts_of = |i: usize| -> Vec<PathBuf> { dest_dirs.iter().map(|d| part_path(&d.join(&files[i].rel))).collect() };
    let finals_of = |i: usize| -> Vec<PathBuf> { dest_dirs.iter().map(|d| d.join(&files[i].rel)).collect() };
    // Vérifications attendues pour un fichier : une par destination où il est copié,
    // plus la seconde lecture de la carte
    let checks = |i: usize| need[i].iter().filter(|&&x| x).count() as u64 + job.source_reread as u64;
    let mut cancelled = false;
    let mut phases: Vec<PhaseTime> = vec![];
    let t_copy = Instant::now();

    // ------------------------------------------------------------ 1. Copie
    let (pool_tx, pool_rx) = channel::<rawio::AlignedBuf>();
    for _ in 0..POOL {
        let _ = pool_tx.send(rawio::AlignedBuf::new(BUF));
    }
    let (wdone_tx, wdone_rx) = channel::<Written>();
    let mut wtx = vec![];
    let mut writers = vec![];
    for _ in 0..nd {
        let (tx, rx) = sync_channel::<WCmd>(POOL);
        let d = wdone_tx.clone();
        writers.push(thread::spawn(move || writer(rx, d)));
        wtx.push(tx);
    }
    drop(wdone_tx);

    let mut src_hash: Vec<Option<String>> = vec![None; n];
    let mut fail: Vec<Option<String>> = vec![None; n];
    let mut copied = 0u64;
    let mut th = Throttle { last: Instant::now() };

    for (i, f) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        // déjà copié et vérifié partout (complément d'un dossier)
        if !need[i].iter().any(|&x| x) {
            continue;
        }
        emit(Event::File { index: i, rel: f.rel.clone(), size: f.size });
        // La source est-elle toujours celle qu'on a analysée ?
        if !source_unchanged(f) {
            fail[i] = Some(tr(lg, "err_src_changed").into());
            copied += f.size;
            continue;
        }
        let mut src = match rawio::open_uncached(&f.abs) {
            Ok((s, _)) => s,
            Err(e) => {
                fail[i] = Some(format!("ouverture source : {e}"));
                copied += f.size;
                continue;
            }
        };
        for (k, (tx, p)) in wtx.iter().zip(parts_of(i)).enumerate() {
            if need[i][k] {
                let _ = tx.send(WCmd::Begin(i, p));
            }
        }
        let mut h = hash::Hasher::new(job.algo);
        let mut rd = rawio::SizedReader::new(f.size);
        let mut fcopied = 0u64;
        let outcome: Result<(), String> = loop {
            if cancel.load(Ordering::Relaxed) {
                break Err("annulé".into());
            }
            let mut b = pool_rx.recv().expect("réserve de tampons");
            match rd.next(&mut src, &mut b) {
                Ok(Some(len)) => {
                    h.update(&b[..len]);
                    let c = Arc::new(Chunk { buf: Some(b), len, pool: pool_tx.clone() });
                    for (k, tx) in wtx.iter().enumerate() {
                        if need[i][k] {
                            let _ = tx.send(WCmd::Data(c.clone()));
                        }
                    }
                    drop(c);
                    copied += len as u64;
                    fcopied += len as u64;
                    if th.ready() {
                        emit(Event::Progress {
                            done: copied,
                            total: work,
                            phase: Phase::Copy,
                            file_index: i,
                            copied,
                            verified: 0,
                        });
                    }
                }
                Ok(None) => {
                    let _ = pool_tx.send(b);
                    break Ok(());
                }
                Err(e) => {
                    let _ = pool_tx.send(b);
                    break Err(read_err(lg, "lecture source", e, f.size));
                }
            }
        };
        let ok = outcome.is_ok();
        for (k, tx) in wtx.iter().enumerate() {
            if need[i][k] {
                let _ = tx.send(WCmd::End(ok));
            }
        }
        match outcome {
            Ok(()) => src_hash[i] = Some(h.finish_hex()),
            Err(e) => {
                copied += f.size - fcopied;
                if e == "annulé" {
                    cancelled = true;
                    break;
                }
                fail[i] = Some(e);
            }
        }
    }
    drop(wtx);
    let last_ok: Vec<Option<PathBuf>> = writers.into_iter().map(|w| w.join().unwrap_or(None)).collect();
    phases.push(PhaseTime {
        step: "copy".into(),
        target: String::new(),
        secs: t_copy.elapsed().as_secs_f64(),
        bytes: (0..n).filter(|&i| src_hash[i].is_some()).map(|i| files[i].size).sum(),
    });
    for w in wdone_rx.iter() {
        if let Err(e) = w.result {
            if !e.is_empty() && fail[w.file].is_none() {
                fail[w.file] = Some(e);
            }
        }
    }

    // ------------------------------------------------------------ 2. Synchronisation, une fois par disque
    if !cancelled {
        let t_sync = Instant::now();
        for (k, d) in dest_dirs.iter().enumerate() {
            if let Err(e) = rawio::flush_volume(d, last_ok[k].as_deref()) {
                let msg = format!("synchronisation disque : {e}");
                for (i, fl) in fail.iter_mut().enumerate() {
                    if src_hash[i].is_some() && fl.is_none() {
                        *fl = Some(msg.clone());
                    }
                }
            }
        }
        phases.push(PhaseTime { step: "sync".into(), target: String::new(), secs: t_sync.elapsed().as_secs_f64(), bytes: 0 });
    }

    // ------------------------------------------------------------ 3. Vérification en parallèle
    // les fichiers déjà copiés partout ont déjà leur résultat
    let mut results: Vec<Option<FileResult>> = prior;
    let verified = Arc::new(AtomicU64::new(0));
    let failed_result = |i: usize, e: String| FileResult {
        rel: files[i].rel.clone(),
        size: files[i].size,
        source_hash: src_hash[i].clone().unwrap_or_default(),
        dests: vec![],
        ok: false,
        error: Some(e),
        uncached: false,
        skipped: false,
    };

    // Fichiers déjà en échec : aucun fichier partiel laissé derrière
    let attempted: Vec<usize> = (0..n).filter(|&i| src_hash[i].is_some() || fail[i].is_some()).collect();
    for &i in &attempted {
        if let Some(e) = fail[i].clone() {
            cleanup(&parts_of(i));
            verified.fetch_add(files[i].size * checks(i), Ordering::Relaxed);
            let r = failed_result(i, e);
            emit(Event::Log {
                level: "error".into(),
                message: format!("{} {} : {}", tr(lg, "msg_fail"), r.rel, r.error.clone().unwrap_or_default()),
            });
            emit(Event::FileResult { index: i, result: r.clone() });
            results[i] = Some(r);
        }
    }
    let todo: Vec<usize> = attempted.iter().copied().filter(|&i| fail[i].is_none()).collect();

    if !cancelled && !todo.is_empty() {
        // Un fil par disque physique : les destinations et la carte
        let mut groups: Vec<(String, Vec<Target>)> = vec![];
        let mut add = |key: String, t: Target| match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(t),
            None => groups.push((key, vec![t])),
        };
        for (k, d) in dest_dirs.iter().enumerate() {
            add(rawio::device_key(d), Target::Dest(k));
        }
        if job.source_reread {
            add(format!("carte:{}", rawio::device_key(&job.source)), Target::Card);
        }

        let (vtx, vrx) = channel::<VMsg>();
        let todo = Arc::new(todo);
        let jobs_files: Arc<Vec<(PathBuf, u64)>> = Arc::new(files.iter().map(|f| (f.abs.clone(), f.size)).collect());
        let parts_all: Arc<Vec<Vec<PathBuf>>> = Arc::new((0..n).map(parts_of).collect());
        let algo = job.algo;
        let timings: Arc<std::sync::Mutex<Vec<(usize, PhaseTime)>>> = Arc::default();
        thread::scope(|scope| {
            for (_, targets) in groups {
                let timings = timings.clone();
                // Étiquette de l'étape : la carte, ou la ou les destinations de ce disque
                let card = targets.contains(&Target::Card);
                let order = targets.iter().map(|t| match t { Target::Dest(k) => *k, Target::Card => usize::MAX }).min().unwrap_or(0);
                let label = targets
                    .iter()
                    .filter_map(|t| match t { Target::Dest(k) => Some(job.destinations[*k].display().to_string()), Target::Card => None })
                    .collect::<Vec<_>>()
                    .join(" + ");
                let vtx = vtx.clone();
                let todo = todo.clone();
                let jf = jobs_files.clone();
                let parts_all = parts_all.clone();
                let verified = verified.clone();
                scope.spawn(move || {
                    let t0 = Instant::now();
                    let mut read = 0u64;
                    let mut buf = rawio::AlignedBuf::new(BUF);
                    for &i in todo.iter() {
                        for &t in &targets {
                            if cancel.load(Ordering::Relaxed) {
                                return;
                            }
                            // pas de relecture là où le fichier n'a pas été copié
                            if let Target::Dest(k) = t {
                                if !need[i][k] {
                                    continue;
                                }
                            }
                            let (path, size) = match t {
                                Target::Dest(k) => (parts_all[i][k].clone(), jf[i].1),
                                Target::Card => {
                                    #[cfg(test)]
                                    if let Some((root, hook)) = BEFORE_REREAD.lock().unwrap().clone() {
                                        if jf[i].0.starts_with(&root) {
                                            hook(&jf[i].0);
                                        }
                                    }
                                    jf[i].clone()
                                }
                            };
                            let mut h = hash::Hasher::new(algo);
                            let mut unc = false;
                            let r = rawio::open_uncached(&path).map_err(rawio::ReadError::Io).and_then(|(mut fh, u)| {
                                unc = u;
                                rawio::read_sized(&mut fh, size, &mut buf, |d| {
                                    if cancel.load(Ordering::Relaxed) {
                                        return Err("annulé".into());
                                    }
                                    h.update(d);
                                    verified.fetch_add(d.len() as u64, Ordering::Relaxed);
                                    Ok(())
                                })
                            });
                            let result = r.map(|()| h.finish_hex());
                            if let Err(rawio::ReadError::Abort(_)) = result {
                                return;
                            }
                            read += size;
                            let _ = vtx.send(VMsg { file: i, target: t, result, uncached: unc });
                        }
                    }
                    let step = if card { "reread" } else { "verify" };
                    let pt = PhaseTime { step: step.into(), target: label, secs: t0.elapsed().as_secs_f64(), bytes: read };
                    timings.lock().unwrap().push((order, pt));
                });
            }
            drop(vtx);

            // Fil principal : progression et finalisation au fil de l'eau
            let mut got: Vec<Vec<VMsg>> = (0..n).map(|_| vec![]).collect();
            let mut th = Throttle { last: Instant::now() };
            let progress = |emit: &mut dyn FnMut(Event)| {
                let v = verified.load(Ordering::Relaxed);
                emit(Event::Progress {
                    done: copied + v,
                    total: work,
                    phase: Phase::Verify,
                    file_index: 0,
                    copied,
                    verified: v,
                });
            };
            loop {
                match vrx.recv_timeout(Duration::from_millis(80)) {
                    Ok(m) => {
                        let i = m.file;
                        got[i].push(m);
                        if got[i].len() as u64 == checks(i) {
                            let r = finalize(
                                lg,
                                &files[i],
                                &finals_of(i),
                                &parts_of(i),
                                &src_hash[i],
                                std::mem::take(&mut got[i]),
                                &need[i],
                                &known[i],
                            );
                            if !r.ok {
                                emit(Event::Log {
                                    level: "error".into(),
                                    message: format!("{} {} : {}", tr(lg, "msg_fail"), r.rel, r.error.clone().unwrap_or_default()),
                                });
                            }
                            emit(Event::FileResult { index: i, result: r.clone() });
                            results[i] = Some(r);
                        }
                        if th.ready() {
                            progress(emit);
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => progress(emit),
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
        }
        // Destinations dans l'ordre, la carte en dernier
        let mut tm = std::mem::take(&mut *timings.lock().unwrap());
        tm.sort_by_key(|(o, _)| *o);
        phases.extend(tm.into_iter().map(|(_, p)| p));
    }

    // Fichiers commencés mais pas finalisés (annulation) : rien ne reste
    for &i in &attempted {
        if results[i].is_none() {
            cleanup(&parts_of(i));
        }
    }
    if !cancelled {
        emit(Event::Progress {
            done: work,
            total: work,
            phase: Phase::Verify,
            file_index: n.saturating_sub(1),
            copied: total_bytes,
            verified: work.saturating_sub(total_bytes),
        });
    }

    // Résultats dans l'ordre des fichiers, sans trou
    let last = results.iter().rposition(|r| r.is_some()).map(|p| p + 1).unwrap_or(0);
    let out = results
        .into_iter()
        .take(last)
        .enumerate()
        .map(|(i, r)| r.unwrap_or_else(|| failed_result(i, "annulé".into())))
        .collect();
    (out, cancelled, phases)
}

/// Toutes les vérifications d'un fichier sont arrivées : verdict et renommage.
fn finalize(
    lg: &str,
    f: &FileEntry,
    finals: &[PathBuf],
    parts: &[PathBuf],
    src_hash: &Option<String>,
    msgs: Vec<VMsg>,
    need: &[bool],
    known: &[Option<String>],
) -> FileResult {
    let source_hash = src_hash.clone().unwrap_or_default();
    // Destinations où le fichier était déjà : sa copie vérifiée d'origine, à condition
    // d'avoir le même hash que la carte aujourd'hui
    let mut dests: Vec<DestCheck> = need
        .iter()
        .zip(known)
        .map(|(&todo, h)| match (todo, h) {
            (false, Some(h)) => DestCheck { ok: *h == source_hash, hash: h.clone() },
            _ => DestCheck { hash: String::new(), ok: false },
        })
        .collect();
    let mut error: Option<String> = None;
    let mut source_error: Option<String> = None;
    let mut uncached = true;
    for m in msgs {
        match m.target {
            Target::Dest(k) => {
                uncached &= m.uncached;
                match m.result {
                    Ok(hx) => dests[k] = DestCheck { ok: hx == source_hash, hash: hx },
                    Err(e) => {
                        if error.is_none() {
                            error = Some(read_err(lg, &format!("relecture {}", parts[k].display()), e, f.size));
                        }
                    }
                }
            }
            // Seconde lecture de la carte : un lecteur ou un câble qui flanche
            // ne renvoie pas deux fois les mêmes données
            Target::Card => match m.result {
                Ok(hx) if hx == source_hash => {}
                Ok(_) => source_error = Some(tr(lg, "err_src_unstable").into()),
                Err(rawio::ReadError::Io(e)) => source_error = Some(format!("{} : {e}", tr(lg, "err_src_reread"))),
                Err(_) => source_error = Some(tr(lg, "err_src_changed").into()),
            },
        }
    }
    // La source a-t-elle changé pendant ce temps ?
    if source_error.is_none() && !source_unchanged(f) {
        source_error = Some(tr(lg, "err_src_changed").into());
    }
    if source_error.is_some() {
        error = source_error;
    }
    // Renommage + date d'origine, ou .HASH_ERREUR si quoi que ce soit est douteux
    let trusted = error.is_none() && dests.iter().all(|d| d.ok);
    for (((p, fin), d), &todo) in parts.iter().zip(finals).zip(&dests).zip(need) {
        if !todo {
            // copie d'origine : on n'y touche pas
            if error.is_none() && !d.ok {
                error = Some(tr(lg, "err_hash").into());
            }
            continue;
        }
        if trusted {
            if let Err(e) = fs::rename(p, fin) {
                error = Some(format!("renommage : {e}"));
            } else {
                if let Some(mt) = f.mtime {
                    let _ = filetime::set_file_mtime(fin, mt);
                }
                // une copie ratée lors d'un déchargement précédent est remplacée par celle-ci
                let _ = fs::remove_file(bad_path(fin));
            }
        } else {
            let _ = fs::rename(p, bad_path(fin));
            if error.is_none() && !d.ok {
                error = Some(tr(lg, "err_hash").into());
            }
        }
    }
    FileResult {
        rel: f.rel.clone(),
        size: f.size,
        source_hash,
        dests,
        ok: trusted && error.is_none(),
        error,
        uncached,
        skipped: false,
    }
}
