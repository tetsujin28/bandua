//! bandua-core : copie d'une carte vers N destinations en une seule lecture,
//! hash à la volée, relecture de chaque copie pour vérification,
//! puis log texte, MHL, JSON et rapport PDF dans chaque destination.

pub mod awake;
pub mod clips;
pub mod hash;
pub mod i18n;
pub mod pdf;
mod pipeline;
pub mod rawio;
mod report;
pub mod volume;

pub use clips::{Brand, Clip};
pub use hash::Algo;
use i18n::{fill, tr};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use walkdir::WalkDir;

pub const APP_NAME: &str = "Bandua";
pub const APP_AUTHOR: &str = "Domingo Olmo Martin";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const BUF: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub source: PathBuf,
    pub destinations: Vec<PathBuf>,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub day: String,
    #[serde(default)]
    pub camera: String,
    #[serde(default)]
    pub card: String,
    #[serde(default)]
    pub operator: String,
    #[serde(default)]
    pub notes: String,
    pub algo: Algo,
    /// Langue des rapports : fr, en, es
    #[serde(default = "default_lang")]
    pub lang: String,
    /// Relire la carte une seconde fois pour repérer un lecteur ou un câble défaillant
    #[serde(default = "default_true")]
    pub source_reread: bool,
}

fn default_lang() -> String {
    "fr".into()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct FileEntry {
    pub rel: String,
    pub size: u64,
    #[serde(skip)]
    pub abs: PathBuf,
    #[serde(skip)]
    pub mtime: Option<filetime::FileTime>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanInfo {
    pub source: PathBuf,
    pub card_label: String,
    pub total_files: usize,
    pub total_bytes: u64,
    pub brand: Brand,
    pub brand_label: String,
    pub clips: Vec<Clip>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DestCheck {
    pub hash: String,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileResult {
    pub rel: String,
    pub size: u64,
    pub source_hash: String,
    pub dests: Vec<DestCheck>,
    pub ok: bool,
    pub error: Option<String>,
    /// Les copies ont été relues sur le disque, sans passer par le cache du système
    pub uncached: bool,
    /// Déjà copié et vérifié lors d'un déchargement précédent, sur toutes les
    /// destinations : relu sur le disque et conforme au MHL, donc pas recopié
    #[serde(default)]
    pub skipped: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClipStatus {
    pub name: String,
    pub rel_path: String,
    pub is_folder: bool,
    pub brand: String,
    pub file_count: usize,
    pub bytes: u64,
    pub ok: bool,
    /// Hash du fichier si le clip est un fichier unique
    pub hash: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub job: Job,
    pub folder_name: String,
    pub dest_dirs: Vec<PathBuf>,
    pub started: DateTime<Local>,
    pub finished: DateTime<Local>,
    pub duration_s: f64,
    pub total_files: usize,
    pub total_bytes: u64,
    pub files_ok: usize,
    pub files_failed: usize,
    pub cancelled: bool,
    pub avg_mb_s: f64,
    pub brand: String,
    pub clips: Vec<ClipStatus>,
    pub files: Vec<FileResult>,
    pub reports: Vec<PathBuf>,
    /// Toutes les relectures ont contourné le cache du système
    pub uncached: bool,
    /// Changements constatés sur la source pendant le déchargement
    /// (fichiers apparus, disparus ou modifiés après leur copie)
    pub source_changes: Vec<String>,
    /// Résultat global, repris tel quel par l'interface
    pub ok: bool,
    /// Durée de chaque étape : copie, synchronisation, relecture de chaque disque et de la carte
    #[serde(default)]
    pub phases: Vec<PhaseTime>,
    /// Complément d'un dossier existant : la carte avait déjà été (en partie) déchargée
    #[serde(default)]
    pub completing: bool,
    /// Fichiers déjà présents et vérifiés sur toutes les destinations, non recopiés
    #[serde(default)]
    pub skipped: usize,
    /// Octets réellement copiés pendant ce déchargement
    #[serde(default)]
    pub copied_bytes: u64,
    /// Rapports qui n'ont pas pu être écrits (un message par destination) :
    /// sans MHL ni rapport à jour, le déchargement n'est pas un succès
    #[serde(default)]
    pub report_errors: Vec<String>,
    /// Complément : copies déjà présentes trouvées abîmées. Même recopiées et
    /// vérifiées, elles sont signalées : le disque est peut-être en cause.
    #[serde(default)]
    pub damaged: Vec<DamagedCopy>,
}

/// Copie qui ne correspondait plus à son MHL quand le dossier a été complété.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamagedCopy {
    /// Destination concernée, telle que choisie par l'utilisateur
    pub dest: String,
    pub rel: String,
    /// Chemin complet de la copie
    pub path: String,
    /// Recopiée depuis la carte et vérifiée
    pub repaired: bool,
}

/// Une étape du déchargement et sa durée, pour comprendre ce qui ralentit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseTime {
    /// existing (relecture des copies déjà présentes), copy, sync, verify (relecture
    /// d'une destination) ou reread (seconde lecture de la carte)
    pub step: String,
    /// Destination(s) relue(s), vide pour les autres étapes
    pub target: String,
    pub secs: f64,
    /// Octets lus ou copiés pendant l'étape (0 pour la synchronisation)
    pub bytes: u64,
}

impl Summary {
    pub fn success(&self) -> bool {
        !self.cancelled
            && self.total_files > 0
            && self.files_failed == 0
            && self.files_ok == self.total_files
            && self.source_changes.is_empty()
            && self.report_errors.is_empty()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// Complément d'un dossier : relecture des copies déjà présentes, avant `Started`
    Checking {
        total_files: usize,
        total_bytes: u64,
        /// Dossier d'origine, celui qui sera complété
        folder_name: String,
    },
    Started { total_files: usize, total_bytes: u64, work_bytes: u64, folder_name: String,
        /// Reprise : fichiers déjà bons partout, qui ne seront pas recopiés
        already: usize,
    },
    File { index: usize, rel: String, size: u64 },
    /// `copied` : octets lus sur la carte et confiés aux destinations ;
    /// `verified` : octets relus (destinations et seconde lecture de la carte)
    Progress { done: u64, total: u64, phase: Phase, file_index: usize, copied: u64, verified: u64 },
    FileResult { index: usize, result: FileResult },
    Log { level: String, message: String },
    Finished { summary: Box<Summary> },
    /// Re-vérification : contenu du MHL, regroupé en clips, envoyé avant `Started`
    Reverify { info: ScanInfo },
    /// Re-vérification terminée
    ReverifyFinished { report: ReverifyReport },
}

/// Résultat d'une re-vérification à partir d'un MHL.
#[derive(Debug, Clone, Serialize)]
pub struct ReverifyReport {
    pub folder: PathBuf,
    pub checked: usize,
    pub total_files: usize,
    pub files_ok: usize,
    /// Fichiers listés dans le MHL mais introuvables
    pub missing: usize,
    /// Fichiers dont le hash (ou la taille) ne correspond plus
    pub mismatched: usize,
    /// Messages d'erreur, un par fichier en défaut
    pub errors: Vec<String>,
    /// Fichiers présents dans le dossier mais absents du MHL (non vérifiés)
    pub extra: Vec<String>,
    pub cancelled: bool,
    pub ok: bool,
    pub mhl: PathBuf,
    pub algo: String,
    pub started: DateTime<Local>,
    pub finished: DateTime<Local>,
    pub duration_s: f64,
    pub total_bytes: u64,
    /// Toutes les relectures ont contourné le cache du système
    pub uncached: bool,
    /// Rapport PDF et log écrits dans le dossier vérifié
    pub reports: Vec<PathBuf>,
    /// Résultat fichier par fichier (pour les rapports, pas envoyé à l'interface)
    #[serde(skip)]
    pub files: Vec<FileResult>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Copy,
    Verify,
    /// Seconde lecture de la carte
    Source,
    /// Relecture des copies déjà présentes, avant de compléter un dossier
    Existing,
}

/// Fichiers système à ne jamais copier.
fn is_junk(name: &str) -> bool {
    matches!(
        name,
        ".DS_Store" | ".Spotlight-V100" | ".Trashes" | ".fseventsd" | ".TemporaryItems"
            | "System Volume Information" | "$RECYCLE.BIN" | "Thumbs.db" | "desktop.ini"
    ) || name.starts_with("._")
}

pub fn scan(source: &Path) -> Result<(Vec<FileEntry>, ScanInfo), String> {
    if !source.is_dir() {
        return Err(format!("Source introuvable : {}", source.display()));
    }
    let mut files = vec![];
    let walker = WalkDir::new(source)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !is_junk(&e.file_name().to_string_lossy()));
    for entry in walker {
        let entry = entry.map_err(|e| format!("Lecture impossible : {e}"))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let md = entry.metadata().map_err(|e| e.to_string())?;
        let rel = entry
            .path()
            .strip_prefix(source)
            .unwrap()
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        files.push(FileEntry {
            rel,
            size: md.len(),
            abs: entry.path().to_path_buf(),
            mtime: Some(filetime::FileTime::from_last_modification_time(&md)),
        });
    }
    let pairs: Vec<(String, u64)> = files.iter().map(|f| (f.rel.clone(), f.size)).collect();
    let clips = clips::group_clips(&pairs);
    let brand = clips::dominant_brand(&clips);
    let card_label = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| source.display().to_string());
    let info = ScanInfo {
        source: source.to_path_buf(),
        card_label,
        total_files: files.len(),
        total_bytes: files.iter().map(|f| f.size).sum(),
        brand,
        brand_label: brand.label().to_string(),
        clips,
    };
    Ok((files, info))
}

/// Espace libre sur le volume qui contient `path`.
pub fn free_space(path: &Path) -> Option<u64> {
    fs2::available_space(path).ok()
}

/// Place nécessaire et place libre d'un disque de destination, pour l'interface.
#[derive(Debug, Clone, Serialize)]
pub struct SpaceGroup {
    /// Destinations situées sur ce disque
    pub paths: Vec<PathBuf>,
    pub need: u64,
    pub free: Option<u64>,
}

/// Même calcul qu'au lancement d'un déchargement, pour la jauge d'espace de l'interface.
pub fn space_check(dests: &[PathBuf], total_bytes: u64, file_count: usize) -> Vec<SpaceGroup> {
    space_needs(dests, total_bytes, file_count)
        .into_iter()
        .map(|(paths, need)| {
            let free = paths.first().and_then(|p| free_space(p));
            SpaceGroup { paths, need, free }
        })
        .collect()
}

/// Marge par fichier : sur le disque, un fichier occupe au moins un bloc entier
/// (128 Kio en exFAT sur les grands disques), ce qui pèse sur les séquences d'images.
const SLACK_PER_FILE: u64 = 128 * 1024;
/// Marge fixe par copie : rapports, MHL, dossiers.
const SLACK_FIXED: u64 = 64 * 1024 * 1024;

/// Place nécessaire sur chaque disque de destination, avec les destinations
/// qu'il contient. Deux destinations sur le même disque comptent deux fois.
pub fn space_needs(dests: &[PathBuf], total_bytes: u64, file_count: usize) -> Vec<(Vec<PathBuf>, u64)> {
    space_needs_each(dests, &vec![(total_bytes, file_count); dests.len()])
}

/// Comme `space_needs`, avec ce qu'il reste à copier sur chaque destination
/// (octets, nombre de fichiers) : sert au complément d'un dossier existant.
fn space_needs_each(dests: &[PathBuf], each: &[(u64, usize)]) -> Vec<(Vec<PathBuf>, u64)> {
    let mut groups: Vec<(String, Vec<PathBuf>, u64)> = vec![];
    for (d, &(bytes, count)) in dests.iter().zip(each) {
        let need = if count == 0 { 0 } else { bytes + count as u64 * SLACK_PER_FILE + SLACK_FIXED };
        let key = rawio::device_key(d);
        match groups.iter_mut().find(|(k, _, _)| *k == key) {
            Some((_, v, n)) => {
                v.push(d.clone());
                *n += need;
            }
            None => groups.push((key, vec![d.clone()], need)),
        }
    }
    groups.into_iter().map(|(_, v, n)| (v, n)).collect()
}

/// Dossier d'origine d'une carte sur une destination, pour le compléter.
struct Prior {
    dir: PathBuf,
    name: String,
    /// Fichiers de la carte cités par le MHL de ce dossier
    matches: usize,
    /// Fichiers déjà copiés, présents avec la bonne taille : chemin -> hash du MHL.
    /// La taille ne prouve rien : ils sont relus avant d'être tenus pour bons.
    have: std::collections::HashMap<String, String>,
}

/// Cherche, parmi les dossiers datés d'une destination, celui où cette carte a
/// déjà été déchargée. Un petit fichier commun à deux cartes (LUT, réglages…) ne
/// suffit pas à les confondre :
/// - TOUS les fichiers cités par le MHL sont sur la carte, avec le même chemin, la
///   même taille, la même date et le même algorithme. Le MHL réécrit ensuite ne
///   peut donc perdre aucun hash ;
/// - au moins un de ces fichiers appartient à un clip (si la carte a des clips).
///
/// Au moindre doute, la carte part dans un nouveau dossier.
/// S'il y en a plusieurs, le plus complet, puis le plus récent.
fn find_prior(dest: &Path, files: &[FileEntry], clips: &[Clip], algo: Algo) -> Option<Prior> {
    let in_clip: std::collections::HashSet<&str> =
        clips.iter().flat_map(|c| &c.files).map(|&i| files[i].rel.as_str()).collect();
    let by_rel: std::collections::HashMap<&str, &FileEntry> = files.iter().map(|f| (f.rel.as_str(), f)).collect();
    let mut best: Option<Prior> = None;
    for entry in fs::read_dir(dest).ok()?.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(txt) = fs::read_to_string(dir.join(format!("{name}.mhl"))) else { continue };
        let Ok(entries) = parse_mhl(&txt) else { continue };
        let mut matches = 0;
        let mut conflict = false;
        let mut clip_seen = in_clip.is_empty();
        let mut have = std::collections::HashMap::new();
        for e in &entries {
            // un fichier du dossier n'est pas sur la carte : c'est une autre carte
            let Some(f) = by_rel.get(e.rel.as_str()) else {
                conflict = true;
                break;
            };
            let same_size = e.size.is_none_or(|s| s == f.size);
            let same_time = match (e.mtime, f.mtime) {
                (Some(a), Some(b)) => (a - b.unix_seconds()).abs() <= 2,
                _ => true,
            };
            // même nom mais autre fichier, ou autre algorithme : ce n'est pas ce dossier
            if !same_size || !same_time || e.algo != algo {
                conflict = true;
                break;
            }
            matches += 1;
            clip_seen |= in_clip.contains(e.rel.as_str());
            let present = fs::metadata(dir.join(&e.rel)).map(|m| m.is_file() && m.len() == f.size).unwrap_or(false);
            if present {
                have.insert(e.rel.clone(), e.hash.clone());
            }
        }
        if conflict || matches == 0 || !clip_seen {
            continue;
        }
        let better = match &best {
            None => true,
            Some(b) => (matches, &name) > (b.matches, &b.name),
        };
        if better {
            best = Some(Prior { dir, name, matches, have });
        }
    }
    best
}

/// Dossiers datés laissés par un déchargement de cette carte interrompu net
/// (coupure de courant, plantage) : des `.bandua-part` et aucun MHL.
/// Ils sont seulement signalés, jamais modifiés ni supprimés.
fn find_interrupted(dest: &Path, files: &[FileEntry]) -> Vec<PathBuf> {
    let dated = |n: &str| {
        let b = n.as_bytes();
        b.len() >= 15
            && b[..15].iter().enumerate().all(|(i, c)| match i {
                4 | 7 => *c == b'-',
                10 => *c == b'_',
                _ => c.is_ascii_digit(),
            })
    };
    let Ok(rd) = fs::read_dir(dest) else { return vec![] };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let dir = e.path();
            dated(&name)
                && dir.is_dir()
                && !dir.join(format!("{name}.mhl")).exists()
                && files.iter().any(|f| part_path(&dir.join(&f.rel)).is_file())
        })
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

fn sanitize(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

/// Nom du dossier daté : 2026-11-06_1633_PROJET_J03_CAMA_A001
pub fn folder_name(job: &Job, at: DateTime<Local>) -> String {
    let mut parts = vec![at.format("%Y-%m-%d_%H%M").to_string()];
    for p in [&job.project, &job.day, &job.camera, &job.card] {
        let s = sanitize(p);
        if !s.is_empty() {
            parts.push(s);
        }
    }
    parts.join("_")
}

fn unique_dir(base: &Path, name: &str) -> PathBuf {
    let mut p = base.join(name);
    let mut n = 2;
    while p.exists() {
        p = base.join(format!("{name}_{n}"));
        n += 1;
    }
    p
}

struct Throttle {
    last: Instant,
}
impl Throttle {
    fn ready(&mut self) -> bool {
        if self.last.elapsed() >= Duration::from_millis(80) {
            self.last = Instant::now();
            true
        } else {
            false
        }
    }
}

/// Lance le déchargement complet. Bloquant : à appeler depuis un thread dédié.
pub fn run(job: &Job, cancel: &AtomicBool, emit: &mut dyn FnMut(Event)) -> Result<Summary, String> {
    if job.destinations.is_empty() {
        return Err(tr(&job.lang, "err_no_dest").into());
    }
    let lg = job.lang.as_str();
    let started = Local::now();
    let t0 = Instant::now();
    if !job.source.is_dir() {
        return Err(fill(tr(lg, "err_src"), &[("p", job.source.display().to_string())]));
    }
    // Pas de mise en veille tant que le déchargement n'est pas terminé
    let _awake = awake::KeepAwake::new();
    let (files, info) = scan(&job.source)?;
    // Une source vide n'est jamais un succès : mauvais dossier, ou carte illisible
    if files.is_empty() {
        return Err(fill(tr(lg, "err_empty"), &[("p", job.source.display().to_string())]));
    }

    // Vérifications préalables
    for d in &job.destinations {
        if !d.is_dir() {
            return Err(fill(tr(lg, "err_dest"), &[("p", d.display().to_string())]));
        }
        if d.starts_with(&job.source) {
            return Err(fill(tr(lg, "err_dest_in_src"), &[("p", d.display().to_string())]));
        }
    }
    // Carte déjà (en partie) déchargée ? On complète alors le dossier d'origine :
    // seuls les fichiers absents sont copiés, sur les seules destinations où ils manquent.
    let mut priors: Vec<Option<Prior>> =
        job.destinations.iter().map(|d| find_prior(d, &files, &info.clips, job.algo)).collect();
    let completing = priors.iter().any(Option::is_some);
    let nd = job.destinations.len();
    for p in job.destinations.iter().flat_map(|d| find_interrupted(d, &files)) {
        emit(Event::Log { level: "warn".into(), message: fill(tr(lg, "msg_interrupted"), &[("p", p.display().to_string())]) });
    }
    // Nom du dossier : celui d'origine si la carte a déjà été déchargée (le plus
    // complet), pour que la carte porte le même nom de dossier sur tous les disques
    let fname = priors
        .iter()
        .flatten()
        .max_by(|a, b| (a.matches, &a.name).cmp(&(b.matches, &b.name)))
        .map(|p| p.name.clone())
        .unwrap_or_else(|| folder_name(job, started));
    // Les copies déjà présentes sont relues sur le disque et comparées à leur MHL :
    // le vert ne s'affiche jamais pour un fichier qui n'a pas été relu.
    let existing: Vec<Vec<(usize, PathBuf, String)>> = priors
        .iter()
        .map(|p| {
            let Some(p) = p else { return vec![] };
            files
                .iter()
                .enumerate()
                .filter_map(|(i, f)| p.have.get(&f.rel).map(|h| (i, p.dir.join(&f.rel), h.clone())))
                .collect()
        })
        .collect();
    let check = pipeline::check_existing(job, &files, &existing, &fname, cancel, emit);
    let stopped = check.cancelled;
    let mut damaged: Vec<DamagedCopy> = vec![];
    if !stopped {
        for (k, i) in &check.bad {
            // Copie abîmée : mise de côté, puis recopiée depuis la carte
            let Some(p) = priors[*k].as_mut() else { continue };
            let path = p.dir.join(&files[*i].rel);
            let _ = fs::rename(&path, bad_path(&path));
            damaged.push(DamagedCopy {
                dest: job.destinations[*k].display().to_string(),
                rel: files[*i].rel.clone(),
                path: path.display().to_string(),
                repaired: false,
            });
            p.have.remove(&files[*i].rel);
        }
    }
    // need[i][k] : le fichier i est à copier sur la destination k
    let need: Vec<Vec<bool>> = files
        .iter()
        .map(|f| priors.iter().map(|p| p.as_ref().is_none_or(|p| !p.have.contains_key(&f.rel))).collect())
        .collect();
    // hash déjà connu (MHL du dossier d'origine) pour les copies existantes
    let known: Vec<Vec<Option<String>>> = files
        .iter()
        .map(|f| priors.iter().map(|p| p.as_ref().and_then(|p| p.have.get(&f.rel).cloned())).collect())
        .collect();
    let each: Vec<(u64, usize)> = (0..nd)
        .map(|k| {
            let idx = (0..files.len()).filter(|&i| need[i][k]);
            (idx.clone().map(|i| files[i].size).sum(), idx.count())
        })
        .collect();

    // Espace libre, disque par disque : deux destinations sur le même disque
    // demandent deux fois la place de ce qu'il reste à copier
    for (ds, need) in space_needs_each(&job.destinations, &each) {
        if need == 0 || stopped {
            continue;
        }
        if let Some(free) = free_space(&ds[0]) {
            if free < need {
                let p = ds.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(" + ");
                return Err(fill(tr(lg, "err_space"), &[("p", p), ("free", hb(lg, free)), ("need", hb(lg, need))]));
            }
        }
    }

    let dest_dirs: Vec<PathBuf> = job
        .destinations
        .iter()
        .zip(&priors)
        .map(|(d, p)| match p {
            Some(p) => p.dir.clone(),
            None => unique_dir(d, &fname),
        })
        .collect();
    for d in dest_dirs.iter().filter(|_| !stopped) {
        fs::create_dir_all(d)
            .map_err(|e| fill(tr(lg, "err_create"), &[("p", d.display().to_string()), ("e", e.to_string())]))?;
    }

    let n = dest_dirs.len() as u64;
    // Travail : pour chaque fichier à copier, 1 lecture de la carte, une relecture
    // par destination concernée, + 1 relecture de la carte en option
    let to_copy: Vec<usize> = (0..files.len()).filter(|&i| need[i].iter().any(|&x| x)).collect();
    let copy_bytes: u64 = to_copy.iter().map(|&i| files[i].size).sum();
    let work: u64 = to_copy
        .iter()
        .map(|&i| files[i].size * (1 + need[i].iter().filter(|&&x| x).count() as u64 + job.source_reread as u64))
        .sum();
    if !stopped {
        emit(Event::Started {
            total_files: files.len(),
            total_bytes: copy_bytes,
            work_bytes: work,
            folder_name: fname.clone(),
            already: need.iter().filter(|r| !r.iter().any(|&x| x)).count(),
        });
    }
    // Fichiers déjà copiés partout, relus à l'instant : pas recopiés
    let prior_results: Vec<Option<FileResult>> = (0..files.len())
        .map(|i| {
            if stopped || need[i].iter().any(|&x| x) {
                return None;
            }
            let hash = known[i].iter().flatten().next().cloned().unwrap_or_default();
            Some(FileResult {
                rel: files[i].rel.clone(),
                size: files[i].size,
                source_hash: hash,
                dests: known[i].iter().map(|h| DestCheck { hash: h.clone().unwrap_or_default(), ok: true }).collect(),
                ok: true,
                error: None,
                uncached: check.uncached,
                skipped: true,
            })
        })
        .collect();
    let skipped = prior_results.iter().flatten().count();
    if completing && !stopped {
        for (k, p) in priors.iter().enumerate() {
            let msg = match p {
                Some(p) => fill(
                    tr(lg, "msg_complete"),
                    &[("p", p.dir.display().to_string()), ("s", p.have.len().to_string()), ("c", each[k].1.to_string())],
                ),
                None => fill(tr(lg, "msg_complete_new"), &[("p", dest_dirs[k].display().to_string())]),
            };
            emit(Event::Log { level: "info".into(), message: msg });
        }
    }
    for (i, r) in prior_results.iter().enumerate() {
        if let Some(r) = r {
            emit(Event::FileResult { index: i, result: r.clone() });
        }
    }
    emit(Event::Log {
        level: "info".into(),
        message: fill(
            tr(lg, "msg_summary"),
            &[
                ("card", info.card_label.clone()),
                ("n", files.len().to_string()),
                ("size", hb(lg, info.total_bytes)),
                ("brand", info.brand_label.clone()),
                ("d", n.to_string()),
            ],
        ),
    });

    let (results, cancelled, mut phases) = if stopped {
        (vec![], true, vec![])
    } else {
        pipeline::offload_files(job, lg, &files, &dest_dirs, &need, &known, prior_results, copy_bytes, work, cancel, emit)
    };
    phases.splice(0..0, check.phases);
    for c in &mut damaged {
        c.repaired = results.iter().any(|r| r.ok && r.rel == c.rel);
    }

    // La carte a-t-elle changé pendant le déchargement ?
    let source_changes = if cancelled { vec![] } else { source_changes(lg, &job.source, &files, &results) };
    for c in &source_changes {
        emit(Event::Log { level: "error".into(), message: c.clone() });
    }

    // Statut par clip
    let clips: Vec<ClipStatus> = info
        .clips
        .iter()
        .map(|c| {
            let ok = c.files.iter().all(|&i| results.get(i).map(|r| r.ok).unwrap_or(false));
            let hash = if c.files.len() == 1 && !c.is_folder {
                results.get(c.files[0]).map(|r| r.source_hash.clone()).filter(|h| !h.is_empty())
            } else {
                None
            };
            ClipStatus {
                name: c.name.clone(),
                rel_path: c.rel_path.clone(),
                is_folder: c.is_folder,
                brand: c.brand.label().to_string(),
                file_count: c.files.len(),
                bytes: c.bytes,
                ok,
                hash,
            }
        })
        .collect();

    let finished = Local::now();
    let secs = t0.elapsed().as_secs_f64().max(0.001);
    let files_ok = results.iter().filter(|r| r.ok).count();
    let mut summary = Summary {
        job: job.clone(),
        folder_name: fname,
        dest_dirs: dest_dirs.clone(),
        started,
        finished,
        duration_s: secs,
        total_files: files.len(),
        total_bytes: info.total_bytes,
        files_ok,
        files_failed: results.len() - files_ok,
        cancelled,
        // Débit sur tout ce qui a été traité : dans un complément, les copies déjà
        // présentes ont été relues, elles comptent autant que les fichiers recopiés
        avg_mb_s: if cancelled { copy_bytes } else { info.total_bytes } as f64 / 1_000_000.0 / secs,
        brand: info.brand_label.clone(),
        clips,
        uncached: results.iter().any(|r| r.ok) && results.iter().filter(|r| r.ok).all(|r| r.uncached),
        files: results,
        reports: vec![],
        source_changes,
        ok: false,
        phases,
        completing,
        skipped,
        copied_bytes: copy_bytes,
        report_errors: vec![],
        damaged,
    };
    summary.ok = summary.success();
    if summary.files_ok > 0 && !summary.uncached {
        emit(Event::Log { level: "warn".into(), message: tr(lg, "msg_cached_warn").into() });
    }

    let mtimes: Vec<Option<filetime::FileTime>> = files.iter().map(|f| f.mtime).collect();
    let rels: Vec<(String, u64)> = files.iter().map(|f| (f.rel.clone(), f.size)).collect();
    // Annulé pendant la relecture des copies existantes : rien n'a changé, les
    // rapports d'origine restent tels quels
    for (k, d) in dest_dirs.iter().enumerate().filter(|_| !stopped) {
        // Hash à garder dans le MHL de ce disque : les copies d'origine relues à
        // l'instant, même si la suite est annulée ou échoue sur un autre disque
        let kept: Vec<Option<String>> = known.iter().map(|row| row[k].clone()).collect();
        let (mut paths, errs) = report::write_all(&summary, d, &mtimes, &kept, &rels);
        summary.reports.append(&mut paths);
        for e in errs {
            let m = fill(tr(lg, "err_report"), &[("p", d.display().to_string()), ("e", e)]);
            emit(Event::Log { level: "error".into(), message: m.clone() });
            summary.report_errors.push(m);
        }
    }
    summary.ok = summary.success();
    emit(Event::Log {
        level: if summary.success() { "ok" } else { "error" }.into(),
        message: if summary.success() {
            fill(
                tr(lg, "msg_done"),
                &[
                    ("n", summary.files_ok.to_string()),
                    ("s", format!("{secs:.0}")),
                    ("r", format!("{:.0}", summary.avg_mb_s)),
                ],
            )
        } else if cancelled {
            tr(lg, "msg_cancelled").into()
        } else if summary.files_failed == 0 && summary.source_changes.is_empty() {
            tr(lg, "msg_reports_failed").into()
        } else if summary.files_failed == 0 {
            fill(tr(lg, "msg_src_changed"), &[("n", summary.source_changes.len().to_string())])
        } else {
            fill(tr(lg, "msg_done_errors"), &[("n", summary.files_failed.to_string())])
        },
    });
    emit(Event::Finished { summary: Box::new(summary.clone()) });
    Ok(summary)
}

fn part_path(final_path: &Path) -> PathBuf {
    let mut s = final_path.as_os_str().to_owned();
    s.push(".bandua-part");
    PathBuf::from(s)
}

/// Nom donné à une copie douteuse, mise de côté : `<fichier>.HASH_ERREUR`
fn bad_path(final_path: &Path) -> PathBuf {
    let mut s = final_path.as_os_str().to_owned();
    s.push(".HASH_ERREUR");
    PathBuf::from(s)
}

/// Taille et date de modification actuelles d'un fichier source.
fn source_sig(p: &Path) -> std::io::Result<(u64, filetime::FileTime)> {
    let md = fs::metadata(p)?;
    Ok((md.len(), filetime::FileTime::from_last_modification_time(&md)))
}

/// Le fichier source est-il resté tel qu'il était à l'analyse de la carte ?
fn source_unchanged(f: &FileEntry) -> bool {
    match source_sig(&f.abs) {
        Ok((size, mt)) => size == f.size && f.mtime.is_none_or(|m| m == mt),
        Err(_) => false,
    }
}

/// Message d'erreur lisible pour une lecture bornée.
fn read_err(lg: &str, what: &str, e: rawio::ReadError, expected: u64) -> String {
    match e {
        rawio::ReadError::Io(e) => format!("{what} : {e}"),
        rawio::ReadError::Short(got) => format!(
            "{what} : {}",
            fill(tr(lg, "err_short"), &[("got", got.to_string()), ("exp", expected.to_string())])
        ),
        rawio::ReadError::Long => format!("{what} : {}", fill(tr(lg, "err_long"), &[("exp", expected.to_string())])),
        rawio::ReadError::Abort(m) => m,
    }
}

fn cleanup(parts: &[PathBuf]) {
    for p in parts {
        let _ = fs::remove_file(p);
    }
}

/// Compare la carte en fin de déchargement avec son état initial :
/// fichiers apparus (non copiés), disparus, ou modifiés après une copie réussie.
fn source_changes(lg: &str, source: &Path, before: &[FileEntry], results: &[FileResult]) -> Vec<String> {
    let after = match scan(source) {
        Ok((files, _)) => files,
        Err(e) => return vec![fill(tr(lg, "chg_unreadable"), &[("e", e)])],
    };
    let mut changes = vec![];
    let old: std::collections::HashMap<&str, (usize, &FileEntry)> =
        before.iter().enumerate().map(|(i, f)| (f.rel.as_str(), (i, f))).collect();
    let new: std::collections::HashMap<&str, &FileEntry> = after.iter().map(|f| (f.rel.as_str(), f)).collect();
    for f in &after {
        match old.get(f.rel.as_str()) {
            None => changes.push(fill(tr(lg, "chg_added"), &[("p", f.rel.clone())])),
            Some((i, o)) => {
                // un fichier déjà en erreur a déjà son propre message
                let copied_ok = results.get(*i).is_some_and(|r| r.ok);
                if copied_ok && (o.size != f.size || o.mtime != f.mtime) {
                    changes.push(fill(tr(lg, "chg_modified"), &[("p", f.rel.clone())]));
                }
            }
        }
    }
    for (i, f) in before.iter().enumerate() {
        if !new.contains_key(f.rel.as_str()) && results.get(i).is_some_and(|r| r.ok) {
            changes.push(fill(tr(lg, "chg_removed"), &[("p", f.rel.clone())]));
        }
    }
    changes
}

pub fn human_bytes(b: u64) -> String {
    hb("fr", b)
}

/// Taille lisible selon la langue (o/Ko/Mo en français, B/KB/MB sinon).
pub fn hb(lang: &str, b: u64) -> String {
    let units = if lang == "fr" { ["o", "Ko", "Mo", "Go", "To"] } else { ["B", "KB", "MB", "GB", "TB"] };
    let mut v = b as f64;
    let mut u = 0;
    while v >= 1000.0 && u < units.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    let txt = if u == 0 { format!("{b} {}", units[0]) } else { format!("{v:.2} {}", units[u]) };
    if lang == "en" { txt } else { txt.replace('.', ",") }
}

/// Une ligne du MHL
struct MhlEntry {
    rel: String,
    size: Option<u64>,
    /// Date de modification notée dans le MHL (secondes Unix)
    mtime: Option<i64>,
    algo: Algo,
    hash: String,
}

fn parse_mhl(txt: &str) -> Result<Vec<MhlEntry>, String> {
    let mut out = vec![];
    for block in txt.split("<hash>").skip(1) {
        let tag = |t: &str| -> Option<String> {
            let a = block.find(&format!("<{t}>"))? + t.len() + 2;
            let b = block[a..].find(&format!("</{t}>"))? + a;
            Some(report::xml_unescape(&block[a..b]))
        };
        let Some(rel) = tag("file") else { continue };
        let (algo, hash) = [Algo::Xxh64, Algo::Xxh3, Algo::Md5, Algo::Sha1]
            .into_iter()
            .find_map(|a| tag(a.mhl_tag()).map(|h| (a, h.trim().to_ascii_lowercase())))
            .ok_or_else(|| format!("aucun hash pour {rel}"))?;
        let size = tag("size").and_then(|v| v.trim().parse::<u64>().ok());
        let mtime = tag("lastmodificationdate")
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v.trim()).ok())
            .map(|d| d.timestamp());
        out.push(MhlEntry { rel: rel.replace('\\', "/"), size, mtime, algo, hash });
    }
    Ok(out)
}

/// Re-vérifie un dossier déjà copié à partir de son MHL, avec les mêmes
/// événements de progression qu'un déchargement (clips, fichiers, progression).
/// Les fichiers sont relus sans passer par le cache du système.
pub fn reverify(
    mhl: &Path,
    lang: &str,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Event),
) -> Result<ReverifyReport, String> {
    let lg = lang;
    let _awake = awake::KeepAwake::new();
    let started = Local::now();
    let t0 = Instant::now();
    let txt = fs::read_to_string(mhl).map_err(|e| format!("{} : {e}", mhl.display()))?;
    let entries = parse_mhl(&txt)?;
    if entries.is_empty() {
        return Err(fill(tr(lg, "err_mhl_empty"), &[("p", mhl.display().to_string())]));
    }
    let root = mhl.parent().unwrap_or(Path::new(".")).to_path_buf();
    // taille notée dans le MHL, sinon taille actuelle du fichier
    let sizes: Vec<u64> = entries
        .iter()
        .map(|e| e.size.or_else(|| fs::metadata(root.join(&e.rel)).ok().map(|m| m.len())).unwrap_or(0))
        .collect();
    let pairs: Vec<(String, u64)> = entries.iter().zip(&sizes).map(|(e, &s)| (e.rel.clone(), s)).collect();
    let clips = clips::group_clips(&pairs);
    let brand = clips::dominant_brand(&clips);
    let total_bytes: u64 = sizes.iter().sum();
    let folder_name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    emit(Event::Reverify {
        info: ScanInfo {
            source: root.clone(),
            card_label: folder_name.clone(),
            total_files: entries.len(),
            total_bytes,
            brand,
            brand_label: brand.label().to_string(),
            clips,
        },
    });
    emit(Event::Started { total_files: entries.len(), total_bytes, work_bytes: total_bytes, folder_name: folder_name.clone(), already: 0 });
    emit(Event::Log {
        level: "info".into(),
        message: fill(
            tr(lg, "msg_reverify"),
            &[("p", root.display().to_string()), ("n", entries.len().to_string()), ("size", hb(lg, total_bytes))],
        ),
    });

    let mut buf = rawio::AlignedBuf::new(BUF);
    let mut th = Throttle { last: Instant::now() };
    let mut done = 0u64;
    let (mut checked, mut files_ok, mut missing, mut mismatched) = (0, 0, 0, 0);
    let mut errors = vec![];
    let mut results: Vec<FileResult> = vec![];
    let mut cancelled = false;
    for (i, (e, &size)) in entries.iter().zip(&sizes).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        emit(Event::File { index: i, rel: e.rel.clone(), size });
        let p = root.join(&e.rel);
        let mut h = hash::Hasher::new(e.algo);
        let base = done;
        let mut uncached = false;
        let res: Result<(), (bool, String)> = match rawio::open_uncached(&p) {
            Err(_) => Err((true, tr(lg, "err_missing").into())),
            Ok((mut f, unc)) => {
                uncached = unc;
                rawio::read_sized(&mut f, size, &mut buf, |d| {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("annulé".into());
                    }
                    h.update(d);
                    done += d.len() as u64;
                    if th.ready() {
                        emit(Event::Progress { done, total: total_bytes, phase: Phase::Verify, file_index: i, copied: total_bytes, verified: done });
                    }
                    Ok(())
                })
                .map_err(|err| match err {
                    rawio::ReadError::Abort(m) => (false, m),
                    other => (false, read_err(lg, tr(lg, "reading"), other, size)),
                })
            }
        };
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        done = base + size;
        emit(Event::Progress { done, total: total_bytes, phase: Phase::Verify, file_index: i, copied: total_bytes, verified: done });
        checked += 1;
        let actual = h.finish_hex();
        let error = match res {
            Ok(()) if actual == e.hash => None,
            Ok(()) => {
                mismatched += 1;
                Some(tr(lg, "err_hash_changed").to_string())
            }
            Err((true, m)) => {
                missing += 1;
                Some(m)
            }
            Err((false, m)) => {
                mismatched += 1;
                Some(m)
            }
        };
        let ok = error.is_none();
        if ok {
            files_ok += 1;
        } else {
            let m = format!("{} {} : {}", tr(lg, "msg_fail"), e.rel, error.clone().unwrap_or_default());
            emit(Event::Log { level: "error".into(), message: m.clone() });
            errors.push(m);
        }
        let missing_file = error.as_deref() == Some(tr(lg, "err_missing"));
        let result = FileResult {
            rel: e.rel.clone(),
            size,
            source_hash: e.hash.clone(),
            dests: if missing_file { vec![] } else { vec![DestCheck { ok, hash: actual }] },
            ok,
            error,
            uncached,
            skipped: false,
        };
        emit(Event::FileResult { index: i, result: result.clone() });
        results.push(result);
    }

    // Fichiers présents dans le dossier mais absents du MHL
    let mut extra = vec![];
    if !cancelled {
        let listed: std::collections::HashSet<&str> = entries.iter().map(|e| e.rel.as_str()).collect();
        let stem = mhl.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if let Ok((files, _)) = scan(&root) {
            for f in files {
                let own_report = !f.rel.contains('/') && f.rel.starts_with(&stem);
                if !listed.contains(f.rel.as_str()) && !own_report {
                    extra.push(f.rel);
                }
            }
        }
        for (n, x) in extra.iter().enumerate() {
            if n == 20 {
                emit(Event::Log {
                    level: "warn".into(),
                    message: fill(tr(lg, "msg_extra_more"), &[("n", (extra.len() - 20).to_string())]),
                });
                break;
            }
            emit(Event::Log { level: "warn".into(), message: fill(tr(lg, "msg_extra"), &[("p", x.clone())]) });
        }
    }

    let ok = !cancelled && errors.is_empty() && checked == entries.len();
    emit(Event::Log {
        level: if ok { "ok" } else { "error" }.into(),
        message: if cancelled {
            tr(lg, "msg_reverify_cancelled").into()
        } else if ok {
            fill(tr(lg, "msg_reverify_ok"), &[("n", files_ok.to_string())])
        } else {
            fill(tr(lg, "msg_reverify_err"), &[("n", errors.len().to_string())])
        },
    });
    let algos: std::collections::BTreeSet<&str> = entries.iter().map(|e| e.algo.label()).collect();
    let mut report = ReverifyReport {
        folder: root,
        checked,
        total_files: entries.len(),
        files_ok,
        missing,
        mismatched,
        errors,
        extra,
        cancelled,
        ok,
        mhl: mhl.to_path_buf(),
        algo: algos.into_iter().collect::<Vec<_>>().join(", "),
        started,
        finished: Local::now(),
        duration_s: t0.elapsed().as_secs_f64().max(0.001),
        total_bytes,
        uncached: results.iter().any(|r| r.dests.len() == 1) && results.iter().filter(|r| r.dests.len() == 1).all(|r| r.uncached),
        reports: vec![],
        files: results,
    };
    // Trace écrite dans le dossier vérifié (un disque en lecture seule n'est pas une erreur)
    match report::write_reverify(&report, lg) {
        Ok(p) => report.reports = p,
        Err(e) => emit(Event::Log {
            level: "warn".into(),
            message: fill(tr(lg, "err_report"), &[("p", report.folder.display().to_string()), ("e", e)]),
        }),
    }
    emit(Event::ReverifyFinished { report: report.clone() });
    Ok(report)
}

/// Re-vérification sans interface (outil en ligne de commande, tests) :
/// renvoie le nombre de fichiers contrôlés et les erreurs.
pub fn verify_mhl(mhl: &Path, cancel: &AtomicBool) -> Result<(usize, Vec<String>), String> {
    let r = reverify(mhl, "fr", cancel, &mut |_| {})?;
    Ok((r.checked, r.errors))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target/test-tmp")
            .join(format!("engine-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Carte factice : un clip RED et un fichier isolé, tailles non alignées
    fn card(root: &Path) -> PathBuf {
        let src = root.join("A001_RED");
        let clip = src.join("A001_C001_1106AB.RDM/A001_C001_1106AB_001.R3D");
        fs::create_dir_all(clip.parent().unwrap()).unwrap();
        fs::write(&clip, (0..3_000_123u32).map(|i| (i % 251) as u8).collect::<Vec<_>>()).unwrap();
        fs::write(src.join("A001_C001_1106AB.RDM/A001_C001_1106AB.RTN"), b"meta").unwrap();
        fs::write(src.join("notes.txt"), b"").unwrap();
        src
    }

    fn job(src: &Path, dests: Vec<PathBuf>) -> Job {
        Job {
            source: src.to_path_buf(),
            destinations: dests,
            project: "TEST".into(),
            day: String::new(),
            camera: String::new(),
            card: String::new(),
            operator: String::new(),
            notes: String::new(),
            algo: Algo::Xxh64,
            lang: "fr".into(),
            source_reread: true,
        }
    }

    fn dests(root: &Path, n: usize) -> Vec<PathBuf> {
        (0..n)
            .map(|i| {
                let d = root.join(format!("dest{i}"));
                fs::create_dir_all(&d).unwrap();
                d
            })
            .collect()
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        WalkDir::new(dir)
            .into_iter()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".bandua-part") || n.ends_with(".HASH_ERREUR"))
            .collect()
    }

    #[test]
    fn offload_two_destinations() {
        let root = tmp("ok");
        let src = card(&root);
        let d = dests(&root, 2);
        let mut work = 0;
        let mut done = 0;
        let s = run(&job(&src, d.clone()), &AtomicBool::new(false), &mut |e| match e {
            Event::Started { work_bytes, total_bytes, .. } => {
                assert_eq!(work_bytes, total_bytes * 4); // copie + 2 relectures + relecture carte
                work = work_bytes;
            }
            Event::Progress { done: dn, .. } => done = dn,
            _ => {}
        })
        .unwrap();
        assert!(s.success(), "{:?}", s.files.iter().filter(|f| !f.ok).collect::<Vec<_>>());
        assert!(s.ok && s.source_changes.is_empty());
        assert_eq!(done, work);
        #[cfg(target_os = "linux")]
        assert!(s.uncached);
        for dd in &s.dest_dirs {
            for f in &s.files {
                assert_eq!(fs::read(dd.join(&f.rel)).unwrap(), fs::read(src.join(&f.rel)).unwrap());
            }
            assert!(leftovers(dd).is_empty());
        }
        let mhl = s.reports.iter().find(|p| p.extension().is_some_and(|e| e == "mhl")).unwrap();
        let (n, errs) = verify_mhl(mhl, &AtomicBool::new(false)).unwrap();
        assert_eq!((n, errs.len()), (3, 0));
        // durée de chaque étape : copie, synchronisation, relecture des disques, seconde lecture de la carte
        let steps: Vec<&str> = s.phases.iter().map(|p| p.step.as_str()).collect();
        assert_eq!(steps.first(), Some(&"copy"));
        assert_eq!(steps.get(1), Some(&"sync"));
        assert_eq!(steps.last(), Some(&"reread"));
        assert!(steps.contains(&"verify"));
        assert_eq!(s.phases[0].bytes, s.total_bytes);
        let log = s.reports.iter().find(|p| p.extension().is_some_and(|e| e == "txt")).unwrap();
        let log = fs::read_to_string(log).unwrap();
        assert!(log.contains(tr("fr", "step_copy")) && log.contains(tr("fr", "step_reread")), "{log}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn single_read_option() {
        let root = tmp("single");
        let src = card(&root);
        let mut j = job(&src, dests(&root, 1));
        j.source_reread = false;
        let s = run(&j, &AtomicBool::new(false), &mut |e| {
            if let Event::Started { work_bytes, total_bytes, .. } = e {
                assert_eq!(work_bytes, total_bytes * 2);
            }
        })
        .unwrap();
        assert!(s.success());
        let _ = fs::remove_dir_all(&root);
    }

    /// Le lecteur renvoie d'autres données à la seconde lecture (même taille, même date)
    #[test]
    fn unstable_reader_is_detected() {
        fn flip(p: &Path) {
            if p.extension().is_some_and(|e| e == "R3D") {
                let mt = filetime::FileTime::from_last_modification_time(&fs::metadata(p).unwrap());
                let mut data = fs::read(p).unwrap();
                data[1_234_567] ^= 0x01;
                fs::write(p, data).unwrap();
                filetime::set_file_mtime(p, mt).unwrap();
            }
        }
        let root = tmp("unstable");
        let src = card(&root);
        *pipeline::BEFORE_REREAD.lock().unwrap() = Some((src.clone(), flip));
        let s = run(&job(&src, dests(&root, 1)), &AtomicBool::new(false), &mut |_| {}).unwrap();
        *pipeline::BEFORE_REREAD.lock().unwrap() = None;
        assert!(!s.success());
        let bad: Vec<_> = s.files.iter().filter(|f| !f.ok).collect();
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].error.as_deref(), Some(tr("fr", "err_src_unstable")));
        // la copie douteuse est marquée, pas présentée comme bonne
        assert_eq!(leftovers(&s.dest_dirs[0]).len(), 1);
        assert!(!s.dest_dirs[0].join(&bad[0].rel).exists());
        let _ = fs::remove_dir_all(&root);
    }

    /// La caméra (ou quelqu'un) écrit sur la carte pendant le déchargement
    #[test]
    fn source_changes_are_detected() {
        let root = tmp("changes");
        let src = card(&root);
        let src2 = src.clone();
        let s = run(&job(&src, dests(&root, 1)), &AtomicBool::new(false), &mut |e| {
            if let Event::File { index: 0, .. } = e {
                // un fichier pas encore copié grossit, un nouveau fichier apparaît
                fs::write(src2.join("notes.txt"), b"ajout").unwrap();
                fs::write(src2.join("A001_C002_1106XY.RDM.txt"), b"nouveau").unwrap();
            }
        })
        .unwrap();
        assert!(!s.success() && !s.ok);
        let bad: Vec<_> = s.files.iter().filter(|f| !f.ok).map(|f| f.rel.as_str()).collect();
        assert_eq!(bad, vec!["notes.txt"]);
        assert_eq!(s.source_changes.len(), 1);
        assert!(s.source_changes[0].contains("A001_C002_1106XY.RDM.txt"));
        assert!(leftovers(&s.dest_dirs[0]).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    /// Re-vérification : fichier abîmé, fichier supprimé, fichier ajouté
    #[test]
    fn reverify_reports_problems() {
        let root = tmp("reverify");
        let src = card(&root);
        let s = run(&job(&src, dests(&root, 1)), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let dir = &s.dest_dirs[0];
        let mhl = s.reports.iter().find(|p| p.extension().is_some_and(|e| e == "mhl")).unwrap();

        let ok = reverify(mhl, "fr", &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert!(ok.ok && ok.extra.is_empty(), "{:?}", ok.extra);
        assert_eq!((ok.checked, ok.files_ok), (3, 3));

        let r3d = dir.join("A001_C001_1106AB.RDM/A001_C001_1106AB_001.R3D");
        let mut data = fs::read(&r3d).unwrap();
        data[10] ^= 0xff;
        fs::write(&r3d, data).unwrap();
        fs::remove_file(dir.join("notes.txt")).unwrap();
        fs::write(dir.join("ajout.txt"), b"x").unwrap();
        let mut clips = 0;
        let mut finished = false;
        let bad = reverify(mhl, "en", &AtomicBool::new(false), &mut |e| match e {
            Event::Reverify { info } => clips = info.clips.len(),
            Event::ReverifyFinished { .. } => finished = true,
            _ => {}
        })
        .unwrap();
        assert!(finished && clips >= 1);
        assert!(!bad.ok);
        assert_eq!((bad.files_ok, bad.missing, bad.mismatched), (1, 1, 1));
        assert_eq!(bad.extra, vec!["ajout.txt".to_string()]);
        assert_eq!(bad.reports.len(), 2);
        assert!(bad.reports.iter().all(|p| p.exists()));
        if std::env::var_os("BANDUA_KEEP").is_some() {
            return; // garder les rapports pour les regarder
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// Séquence d'images (.ari, DNG) : beaucoup de petits fichiers,
    /// trois destinations, résultats dans l'ordre et un seul par fichier
    #[test]
    fn many_frames_three_destinations() {
        let root = tmp("frames");
        let src = root.join("A001R1AB");
        let clip = src.join("A001C001_220101_R1AB");
        fs::create_dir_all(&clip).unwrap();
        for i in 0..150u32 {
            let data: Vec<u8> = (0..(40_000 + i * 997)).map(|b| (b.wrapping_mul(i + 7) % 253) as u8).collect();
            fs::write(clip.join(format!("A001C001_220101_R1AB.{i:07}.ari")), data).unwrap();
        }
        let mut seen = vec![0u32; 150];
        let s = run(&job(&src, dests(&root, 3)), &AtomicBool::new(false), &mut |e| {
            if let Event::FileResult { index, .. } = e {
                seen[index] += 1;
            }
        })
        .unwrap();
        assert!(s.success(), "{:?}", s.files.iter().find(|f| !f.ok));
        assert!(seen.iter().all(|&c| c == 1));
        assert_eq!(s.files.len(), 150);
        for (f, r) in scan(&src).unwrap().0.iter().zip(&s.files) {
            assert_eq!(f.rel, r.rel);
        }
        for dd in &s.dest_dirs {
            assert!(leftovers(dd).is_empty());
            for f in &s.files {
                assert_eq!(fs::read(dd.join(&f.rel)).unwrap(), fs::read(src.join(&f.rel)).unwrap());
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// Une destination refuse un fichier : ce fichier échoue, les autres passent,
    /// et rien n'est présenté comme bon sur aucun disque
    #[test]
    fn write_failure_on_one_destination() {
        let root = tmp("writefail");
        let src = card(&root);
        let d = dests(&root, 2);
        let d2 = d[1].clone();
        let mut folder = String::new();
        let s = run(&job(&src, d), &AtomicBool::new(false), &mut |e| match e {
            Event::Started { folder_name, .. } => folder = folder_name,
            // un dossier à la place du fichier partiel : sa création échouera
            Event::File { index: 1, rel, .. } => {
                fs::create_dir_all(d2.join(&folder).join(format!("{rel}.bandua-part"))).unwrap();
            }
            _ => {}
        })
        .unwrap();
        assert!(!s.success());
        let bad: Vec<_> = s.files.iter().filter(|f| !f.ok).collect();
        assert_eq!(bad.len(), 1);
        assert!(bad[0].error.as_deref().unwrap_or("").contains("création"));
        // le fichier en échec n'existe sous son nom final sur aucune destination
        for dd in &s.dest_dirs {
            assert!(!dd.join(&bad[0].rel).exists());
        }
        assert_eq!(s.files_ok, 2);
        let _ = fs::remove_dir_all(&root);
    }

    /// Annulation pendant la copie : aucun fichier partiel ne reste
    #[test]
    fn cancel_during_copy_leaves_nothing() {
        let root = tmp("cancel");
        let src = card(&root);
        let cancel = AtomicBool::new(false);
        let s = run(&job(&src, dests(&root, 2)), &cancel, &mut |e| {
            if let Event::File { index: 1, .. } = e {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
        assert!(s.cancelled && !s.success());
        for dd in &s.dest_dirs {
            assert!(leftovers(dd).is_empty(), "{:?}", leftovers(dd));
            // rien n'a été vérifié, rien ne porte son nom définitif
            for f in scan(&src).unwrap().0 {
                assert!(!dd.join(&f.rel).exists(), "{}", f.rel);
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// Un fichier modifié sur la carte après avoir été copié avec succès
    #[test]
    fn change_after_copy_is_detected() {
        let root = tmp("after");
        let src = card(&root);
        let src2 = src.clone();
        let s = run(&job(&src, dests(&root, 1)), &AtomicBool::new(false), &mut |e| {
            if let Event::FileResult { index: 0, result } = e {
                fs::write(src2.join(&result.rel), b"ecrase").unwrap();
            }
        })
        .unwrap();
        assert_eq!(s.files_failed, 0);
        assert!(!s.success());
        assert_eq!(s.source_changes.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }
    /// Un disque lâche en pleine copie (déconnecté ou plein) : les fichiers
    /// déjà copiés restent bons, tous les suivants sont en échec sur toutes
    /// les destinations, et aucun fichier partiel ne reste nulle part
    #[test]
    fn destination_fails_mid_copy() {
        let root = tmp("diskfail");
        let src = card(&root);
        let d = dests(&root, 2);
        let d2 = d[1].clone();
        let rels: Vec<String> = scan(&src).unwrap().0.into_iter().map(|f| f.rel).collect();
        let mut folder = String::new();
        let s = run(&job(&src, d), &AtomicBool::new(false), &mut |e| match e {
            Event::Started { folder_name, .. } => folder = folder_name,
            // à partir du 2e fichier, le second disque refuse tout
            Event::File { index: 1, .. } => {
                for rel in &rels[1..] {
                    fs::create_dir_all(d2.join(&folder).join(format!("{rel}.bandua-part"))).unwrap();
                }
            }
            _ => {}
        })
        .unwrap();
        assert!(!s.success() && !s.ok && !s.cancelled);
        assert_eq!((s.total_files, s.files_ok, s.files_failed), (3, 1, 2));
        assert!(s.files[0].ok);
        for f in &s.files[1..] {
            assert!(f.error.as_deref().unwrap_or("").contains("création"), "{:?}", f.error);
            assert!(!s.dest_dirs[0].join(&f.rel).exists());
        }
        assert!(leftovers(&s.dest_dirs[0]).is_empty(), "{:?}", leftovers(&s.dest_dirs[0]));
        for dd in &s.dest_dirs {
            assert!(dd.join(&s.files[0].rel).exists());
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// Annulation pendant la vérification : aucun fichier partiel ne reste,
    /// seuls les fichiers déjà entièrement vérifiés portent leur nom définitif
    #[test]
    fn cancel_during_verification() {
        let root = tmp("cancelverify");
        let src = root.join("A001R1AB");
        let clip = src.join("A001C001_220101_R1AB");
        fs::create_dir_all(&clip).unwrap();
        for i in 0..80u32 {
            fs::write(clip.join(format!("A001C001_220101_R1AB.{i:07}.ari")), vec![(i % 251) as u8; 300_000]).unwrap();
        }
        let cancel = AtomicBool::new(false);
        let s = run(&job(&src, dests(&root, 2)), &cancel, &mut |e| {
            // premier fichier vérifié : on annule pendant la vérification des autres
            if let Event::FileResult { index: 0, .. } = e {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
        assert!(s.cancelled && !s.success());
        for dd in &s.dest_dirs {
            assert!(leftovers(dd).is_empty(), "{:?}", leftovers(dd));
            for f in &s.files {
                assert_eq!(dd.join(&f.rel).exists(), f.ok, "{}", f.rel);
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// Espace libre : deux destinations sur le même disque comptent deux fois,
    /// avec une marge pour les rapports et les blocs des petits fichiers
    #[test]
    fn space_is_counted_per_disk() {
        let root = tmp("space");
        let d = dests(&root, 2);
        let needs = space_needs(&d, 1_000_000_000, 100);
        assert_eq!(needs.len(), 1);
        assert_eq!(needs[0].0, d);
        let per_copy = 1_000_000_000 + 100 * SLACK_PER_FILE + SLACK_FIXED;
        assert_eq!(needs[0].1, 2 * per_copy);
        let one = space_needs(&d[..1], 1_000_000_000, 100);
        assert_eq!(one[0].1, per_copy);
        let _ = fs::remove_dir_all(&root);
    }

    /// La garde anti-veille se crée et se libère sans erreur
    #[test]
    fn keep_awake_guard() {
        let g = awake::KeepAwake::new();
        #[cfg(any(windows, target_os = "macos"))]
        assert!(g.active());
        drop(g);
    }
    /// Séquence d'images de test (petits fichiers)
    fn frames(root: &Path, n: u32) -> PathBuf {
        let src = root.join("A002R1AB");
        let clip = src.join("A002C001_220101_R1AB");
        fs::create_dir_all(&clip).unwrap();
        for i in 0..n {
            fs::write(clip.join(format!("A002C001_220101_R1AB.{i:07}.ari")), vec![(i % 251) as u8; 200_000 + i as usize]).unwrap();
        }
        src
    }

    fn all_copied(s: &Summary, src: &Path) {
        for dd in &s.dest_dirs {
            assert!(leftovers(dd).is_empty(), "{:?}", leftovers(dd));
            for f in scan(src).unwrap().0 {
                assert_eq!(fs::read(dd.join(&f.rel)).unwrap(), fs::read(&f.abs).unwrap(), "{}", f.rel);
            }
            let mhl = dd.join(format!("{}.mhl", dd.file_name().unwrap().to_string_lossy()));
            let (n, errs) = verify_mhl(&mhl, &AtomicBool::new(false)).unwrap();
            assert_eq!((n, errs.len()), (s.total_files, 0), "{errs:?}");
        }
    }

    /// Reprise après une annulation : on relance la carte, Bandua complète le
    /// même dossier sans recopier ce qui était déjà vérifié
    #[test]
    fn resume_completes_same_folder() {
        let root = tmp("resume");
        let src = frames(&root, 80);
        let d = dests(&root, 2);
        let cancel = AtomicBool::new(false);
        let s1 = run(&job(&src, d.clone()), &cancel, &mut |e| {
            if let Event::FileResult { index: 0, .. } = e {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
        assert!(s1.cancelled && s1.files_ok >= 1);
        let mut copied_again = vec![];
        let mut resumed = 0;
        let s2 = run(&job(&src, d), &AtomicBool::new(false), &mut |e| {
            if let Event::Started { already, .. } = e {
                resumed = already;
            } else if let Event::File { rel, .. } = e {
                copied_again.push(rel);
            }
        })
        .unwrap();
        assert!(s2.success(), "{:?}", s2.files.iter().find(|f| !f.ok));
        assert!(s2.completing);
        assert_eq!(s2.dest_dirs, s1.dest_dirs);
        assert_eq!((s2.skipped, resumed), (s1.files_ok, s1.files_ok));
        assert!(s2.damaged.is_empty());
        assert_eq!(copied_again.len(), 80 - s1.files_ok);
        all_copied(&s2, &src);
        // le log garde l'historique
        let name = s2.dest_dirs[0].file_name().unwrap().to_string_lossy().into_owned();
        let log = fs::read_to_string(s2.dest_dirs[0].join(format!("{name}_log.txt"))).unwrap();
        assert!(log.contains(tr("fr", "prev_log")) && log.contains(tr("fr", "completion_short")));
        let _ = fs::remove_dir_all(&root);
    }

    /// Nouveau disque ajouté après coup : il reçoit la carte dans un dossier du
    /// même nom, l'ancien disque n'est pas réécrit
    #[test]
    fn new_destination_gets_same_folder_name() {
        let root = tmp("newdest");
        let src = card(&root);
        let d = dests(&root, 2);
        let s1 = run(&job(&src, vec![d[0].clone()]), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert!(s1.success());
        let s2 = run(&job(&src, d.clone()), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert!(s2.success(), "{:?}", s2.files.iter().find(|f| !f.ok));
        assert!(s2.completing);
        assert_eq!(s2.skipped, 0); // tout manquait sur le second disque
        assert_eq!(s2.dest_dirs[0], s1.dest_dirs[0]);
        assert_eq!(s2.dest_dirs[1], d[1].join(s1.dest_dirs[0].file_name().unwrap()));
        all_copied(&s2, &src);
        let _ = fs::remove_dir_all(&root);
    }

    /// Carte déjà entièrement copiée : tout est relu, rien n'est recopié
    #[test]
    fn nothing_left_to_copy() {
        let root = tmp("nothing");
        let src = card(&root);
        let d = dests(&root, 2);
        let s1 = run(&job(&src, d.clone()), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let mut files = 0;
        let s2 = run(&job(&src, d), &AtomicBool::new(false), &mut |e| {
            if let Event::File { .. } = e {
                files += 1;
            }
        })
        .unwrap();
        assert!(s2.success() && s2.completing);
        assert_eq!((files, s2.skipped, s2.copied_bytes), (0, 3, 0));
        // tout a été relu : le débit moyen n'est pas nul
        assert!(s2.avg_mb_s > 0.0);
        assert_eq!(s2.dest_dirs, s1.dest_dirs);
        all_copied(&s2, &src);
        // la date de modification est bien relue dans le MHL
        let mhl = fs::read_to_string(s2.reports.iter().find(|p| p.extension().is_some_and(|e| e == "mhl")).unwrap()).unwrap();
        assert!(parse_mhl(&mhl).unwrap().iter().all(|e| e.mtime.is_some()));
        let _ = fs::remove_dir_all(&root);
    }

    /// Une autre carte qui porte les mêmes noms de fichiers (taille ou date
    /// différentes) n'est jamais mélangée au dossier existant
    #[test]
    fn other_card_same_names_gets_new_folder() {
        let root = tmp("othercard");
        let src = card(&root);
        let d = dests(&root, 1);
        let s1 = run(&job(&src, d.clone()), &AtomicBool::new(false), &mut |_| {}).unwrap();
        fs::write(src.join("A001_C001_1106AB.RDM/A001_C001_1106AB.RTN"), b"autre carte").unwrap();
        let s2 = run(&job(&src, d), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert!(s2.success() && !s2.completing && s2.skipped == 0);
        assert_ne!(s2.dest_dirs[0], s1.dest_dirs[0]);
        // le premier dossier est intact
        assert_eq!(fs::read(s1.dest_dirs[0].join("A001_C001_1106AB.RDM/A001_C001_1106AB.RTN")).unwrap(), b"meta");
        let _ = fs::remove_dir_all(&root);
    }

    fn mhl_of(dir: &Path) -> PathBuf {
        dir.join(format!("{}.mhl", dir.file_name().unwrap().to_string_lossy()))
    }

    /// Carte avec un clip à son nom et une LUT commune à toutes les cartes
    fn card_with_lut(root: &Path, name: &str) -> PathBuf {
        let src = root.join(name);
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join(format!("{name}_C001.braw")), name.repeat(50_000)).unwrap();
        let lut = src.join("LOOK.cube");
        fs::write(&lut, b"LUT de la production").unwrap();
        filetime::set_file_mtime(&lut, filetime::FileTime::from_unix_time(1_700_000_000, 0)).unwrap();
        src
    }

    /// Un petit fichier commun ne suffit pas à confondre deux cartes : chacune
    /// garde son dossier, et le MHL de la première garde ses hash
    #[test]
    fn shared_file_does_not_mix_cards() {
        let root = tmp("shared");
        let (a, b) = (card_with_lut(&root, "A001"), card_with_lut(&root, "A002"));
        let d = dests(&root, 1);
        let go = || AtomicBool::new(false);
        let s1 = run(&job(&a, d.clone()), &go(), &mut |_| {}).unwrap();
        let before = fs::read(mhl_of(&s1.dest_dirs[0])).unwrap();
        let s2 = run(&job(&b, d.clone()), &go(), &mut |_| {}).unwrap();
        assert!(s2.success() && !s2.completing && s2.skipped == 0);
        assert_ne!(s1.dest_dirs, s2.dest_dirs);
        assert_eq!(fs::read(mhl_of(&s1.dest_dirs[0])).unwrap(), before);
        all_copied(&s1, &a);
        all_copied(&s2, &b);
        // la première carte retrouve bien son propre dossier
        let s3 = run(&job(&a, d), &go(), &mut |_| {}).unwrap();
        assert!(s3.completing && s3.dest_dirs == s1.dest_dirs);
        let _ = fs::remove_dir_all(&root);
    }

    /// Même si le MHL existant ne cite que le fichier commun (carte annulée très tôt)
    #[test]
    fn shared_file_alone_is_not_a_card() {
        let root = tmp("sharedalone");
        let (a, b) = (card_with_lut(&root, "A001"), card_with_lut(&root, "A002"));
        fs::remove_file(a.join("A001_C001.braw")).unwrap();
        let d = dests(&root, 1);
        let s1 = run(&job(&a, d.clone()), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let s2 = run(&job(&b, d), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert!(s2.success() && !s2.completing);
        assert_ne!(s1.dest_dirs, s2.dest_dirs);
        let _ = fs::remove_dir_all(&root);
    }

    /// Une copie abîmée depuis (même taille, même date) n'est jamais annoncée
    /// comme vérifiée : elle est détectée puis recopiée, sur le seul disque touché
    #[test]
    fn damaged_copy_is_found_and_copied_again() {
        let root = tmp("damaged");
        let src = card(&root);
        let d = dests(&root, 2);
        let s1 = run(&job(&src, d.clone()), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let clip = "A001_C001_1106AB.RDM/A001_C001_1106AB_001.R3D";
        let bad = s1.dest_dirs[1].join(clip);
        let mt = filetime::FileTime::from_last_modification_time(&fs::metadata(&bad).unwrap());
        let mut data = fs::read(&bad).unwrap();
        data[1_000_000] ^= 1;
        fs::write(&bad, data).unwrap();
        filetime::set_file_mtime(&bad, mt).unwrap();
        let (mut copied, mut warned, mut checking, mut announced) = (vec![], false, false, 0);
        let s2 = run(&job(&src, d), &AtomicBool::new(false), &mut |e| match e {
            Event::Checking { total_files, folder_name, .. } => {
                assert_eq!((total_files, &folder_name), (6, &s1.folder_name));
                checking = true;
            }
            Event::File { rel, .. } => copied.push(rel),
            // reprise annoncée d'abord, copie abîmée signalée avant la copie
            Event::Log { level, message } if message.contains("abîmée") => {
                assert!(level == "warn" && announced == 2 && copied.is_empty());
                warned = true;
            }
            Event::Log { message, .. } => announced += message.contains("Reprise") as u32,
            _ => {}
        })
        .unwrap();
        assert!(s2.success() && checking && warned);
        assert_eq!(copied, [clip]);
        // l'incident reste écrit dans le log et le JSON, même réparé
        assert_eq!(s2.damaged.len(), 1);
        assert!(s2.damaged[0].repaired && s2.damaged[0].rel == clip);
        for p in s2.reports.iter().filter(|p| p.to_string_lossy().ends_with("_log.txt")) {
            let log = fs::read_to_string(p).unwrap();
            assert!(log.contains(tr("fr", "damaged_title")) && log.contains(&s2.damaged[0].path), "{log}");
        }
        assert_eq!(s2.dest_dirs, s1.dest_dirs);
        all_copied(&s2, &src);
        let _ = fs::remove_dir_all(&root);
    }

    /// Annulation pendant la relecture des copies existantes : le dossier et ses
    /// rapports restent exactement comme ils étaient
    #[test]
    fn cancel_while_checking_changes_nothing() {
        let root = tmp("cancelcheck");
        let src = card(&root);
        let d = dests(&root, 2);
        let s1 = run(&job(&src, vec![d[0].clone()]), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let before = fs::read(mhl_of(&s1.dest_dirs[0])).unwrap();
        let cancel = AtomicBool::new(false);
        let s2 = run(&job(&src, d.clone()), &cancel, &mut |e| {
            if let Event::Checking { .. } = e {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
        assert!(s2.cancelled && !s2.success() && s2.reports.is_empty());
        assert_eq!(fs::read(mhl_of(&s1.dest_dirs[0])).unwrap(), before);
        assert_eq!(fs::read_dir(&d[1]).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    /// Annulation pendant l'ajout d'un second disque : le MHL du premier disque
    /// garde tous ses hash
    #[test]
    fn cancelled_completion_keeps_the_hashes() {
        let root = tmp("keephashes");
        let src = frames(&root, 40);
        let d = dests(&root, 2);
        let s1 = run(&job(&src, vec![d[0].clone()]), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let cancel = AtomicBool::new(false);
        let s2 = run(&job(&src, d), &cancel, &mut |e| {
            if let Event::File { index: 3, .. } = e {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
        assert!(s2.cancelled);
        let (n, errs) = verify_mhl(&mhl_of(&s1.dest_dirs[0]), &AtomicBool::new(false)).unwrap();
        assert_eq!((n, errs.len()), (40, 0));
        let _ = fs::remove_dir_all(&root);
    }

    /// Un rapport impossible à écrire : ce n'est pas un succès, mais les autres
    /// rapports, MHL compris, sont bien écrits
    #[test]
    fn unwritten_report_is_not_a_success() {
        let root = tmp("noreport");
        let src = card(&root);
        let s = run(&job(&src, dests(&root, 1)), &AtomicBool::new(false), &mut |e| {
            if let Event::Log { message, .. } = e {
                // un dossier à la place du PDF : son écriture échouera
                if message.contains("destination(s)") {
                    let dir = fs::read_dir(root.join("dest0")).unwrap().next().unwrap().unwrap().path();
                    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
                    fs::create_dir_all(dir.join(format!("{name}_rapport.pdf"))).unwrap();
                }
            }
        })
        .unwrap();
        assert_eq!((s.files_ok, s.files_failed, s.report_errors.len()), (3, 0, 1));
        assert!(!s.ok && !s.success());
        assert_eq!(s.reports.len(), 3);
        all_copied(&s, &src);
        let _ = fs::remove_dir_all(&root);
    }

    /// Une source vide est une erreur, et ne crée aucun dossier
    #[test]
    fn empty_source_is_an_error() {
        let root = tmp("empty");
        let src = root.join("VIDE");
        fs::create_dir_all(src.join("DCIM")).unwrap();
        fs::write(src.join(".DS_Store"), b"x").unwrap();
        let d = dests(&root, 1);
        assert!(run(&job(&src, d.clone()), &AtomicBool::new(false), &mut |_| {}).is_err());
        assert_eq!(fs::read_dir(&d[0]).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    /// Restes d'une coupure brutale : signalés, jamais touchés
    #[test]
    fn interrupted_folder_is_reported() {
        let root = tmp("interrupted");
        let src = card(&root);
        let d = dests(&root, 1);
        let old = d[0].join("2026-01-02_0304_TEST");
        let part = part_path(&old.join("notes.txt"));
        fs::create_dir_all(&old).unwrap();
        fs::write(&part, b"reste").unwrap();
        let mut warned = 0;
        let s = run(&job(&src, d), &AtomicBool::new(false), &mut |e| {
            if let Event::Log { level, message } = e {
                warned += (level == "warn" && message.contains("2026-01-02_0304_TEST")) as u32;
            }
        })
        .unwrap();
        assert!(s.success() && !s.completing);
        assert_eq!(warned, 1);
        assert_eq!(fs::read(&part).unwrap(), b"reste");
        all_copied(&s, &src);
        let _ = fs::remove_dir_all(&root);
    }
}
