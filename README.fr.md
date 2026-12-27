<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" alt="Logo Bandua">
</p>

<h1 align="center">Bandua</h1>
<p align="center"><b>by Domingo Olmo Martin</b></p>
<p align="center">
  <a href="README.md">English</a> · <b>Français</b> · <a href="README.es.md">Español</a>
</p>

Bandua décharge vos cartes caméra vers plusieurs disques en même temps, vérifie chaque copie par rapport à la source grâce à un hash, et produit un log, un MHL et un rapport PDF à transmettre au monteur ou au labo.

Gratuit, pour Windows et macOS. Interface et rapports en français, anglais et espagnol.

> Bandua est une divinité protectrice de l'ouest de la péninsule Ibérique. Ici, elle veille sur vos rushes.

<p align="center"><img src="docs/screenshots/offload_fr.png" width="860" alt="Déchargement en cours"></p>

## Télécharger

Rendez-vous sur la **[page des Releases](https://github.com/tetsujin28/bandua/releases)** et choisissez le fichier pour votre ordinateur :

| Système | Fichier |
|---|---|
| Windows (sans installation) | `Bandua_x.y.z_portable.exe` |
| Windows (installeur) | `Bandua_x.y.z_x64-setup.exe` ou `.msi` |
| macOS (Intel et Apple Silicon) | `Bandua_x.y.z_universal.dmg` |

**Premier lancement.** L'application n'est pas encore signée, votre système affichera donc un avertissement une seule fois :
- **Windows** : cliquez sur « Informations complémentaires », puis « Exécuter quand même ».
- **macOS** : double-cliquez sur l'application, puis fermez le message de blocage. Ouvrez Réglages Système > Confidentialité et sécurité, descendez jusqu'à la section Sécurité et cliquez sur « Ouvrir quand même » à côté du nom de l'application ; confirmez avec le mot de passe de session (demandé une seule fois). Si le bouton n'apparaît pas, ouvrez le Terminal et tapez `xattr -dr com.apple.quarantine ` suivi de l'application glissée dans la fenêtre.

Votre navigateur peut aussi signaler le téléchargement comme inhabituel ou dangereux : c'est fréquent pour une application récente et non signée. Conservez le fichier depuis le panneau des téléchargements et, en cas de doute, faites-le analyser sur [VirusTotal](https://www.virustotal.com).

**Nouvelles versions.** Au lancement, l'application demande une fois à GitHub si une version plus récente existe et, si c'est le cas, l'indique en haut à droite ; un clic ouvre la page de téléchargement. Rien ne s'installe tout seul et aucune autre donnée n'est envoyée. Vous pouvez désactiver cette vérification dans les Réglages (la roue dentée).

## Ce que fait Bandua

- **Copie en une seule passe** vers 1, 2 destinations ou plus en même temps.
- **Vérifie chaque copie** en la relisant depuis le disque de destination et en comparant les hash (xxHash64 par défaut, XXH3, MD5 ou SHA-1). La relecture contourne le cache du système : c'est bien le disque qui est vérifié, pas une copie en mémoire. Une fois la carte copiée, tous les disques et la carte sont relus en parallèle. Un fichier ne prend son nom définitif qu'une fois vérifié.
- **Relit la carte une seconde fois** (option activée par défaut) pour repérer un lecteur de cartes, un câble ou une carte défaillant.
- **Surveille la carte pendant le déchargement** : un fichier qui change, apparaît ou disparaît fait échouer le déchargement, pour ne jamais formater une carte encore en cours d'écriture.
- **Crée un dossier daté** dans chaque destination, par exemple `2026-11-06_1633_PROJET_J03_A_A003`.
- **Copie la carte à l'identique** : RED (.RDM / .RDC), ARRI (ARRIRAW, MXF, ProRes), Blackmagic (BRAW), Sony, Canon, GoPro, DJI… sans les fichiers système parasites.
- **Reconnaît les clips** pour les lister proprement dans le rapport (un dossier .RDC RED = un clip).
- **Écrit 4 rapports** dans chaque dossier daté : un rapport PDF, un log texte, un fichier MHL (lisible par Silverstack, ShotPut, Hedge…) et un fichier JSON.
- **Re-vérifie** un dossier existant à partir de son MHL, avant de formater une carte ou de livrer un disque : progression, statut de chaque clip (vérifié, abîmé, manquant), fichiers ajoutés au dossier signalés, rapport PDF et log écrits à côté du MHL.
- **Contrôle l'espace libre** disque par disque et vous prévient avant de commencer : deux destinations sur le même disque demandent deux fois la taille de la carte.
- **Empêche la mise en veille** pendant un déchargement ou une re-vérification, pour qu'un portable laissé seul ne coupe pas les disques en pleine copie (Windows et macOS).
- **Bouton « Nouveau déchargement »** pour enchaîner les cartes : destinations et informations du projet sont conservées.
- **Complète une carte déjà déchargée** (après une annulation, ou pour ajouter un disque) : les copies déjà présentes sont relues et contrôlées, puis seuls les fichiers manquants sont copiés, dans le dossier d'origine.
- **Fenêtre verte « Carte vérifiée »** à la fin, avec un bouton pour **éjecter la carte**, et un son que vous pouvez couper dans les Réglages.
- **Indique la durée de chaque étape** (copie de la carte, écriture, relecture de chaque disque, seconde lecture de la carte) dans le log et le PDF.

## Utilisation

1. Cliquez sur **Source** et sélectionnez la carte.
2. Ajoutez une ou plusieurs **destinations**.
3. Renseignez le projet, le jour de tournage, la caméra et la carte (le numéro de carte se remplit automatiquement à partir des noms de clips).
4. Cliquez sur **Lancer le déchargement**. Le cercle indique la part de la carte copiée, puis « vérification / patientez » pendant les derniers contrôles.
5. Attendez que le cercle passe au vert et le bandeau **CARTE VÉRIFIÉE** avant de formater la carte. Un clic sur une destination ouvre le dossier copié.

Pour contrôler un disque plus tard (avant de formater une carte ou à la livraison d'un disque), cliquez sur **Re-vérifier un MHL** et choisissez le fichier `.mhl` du dossier daté.

Le **[mode d'emploi détaillé](docs/GUIDE.fr.md)** décrit chaque écran, les rapports, la re-vérification et la conduite à tenir en cas d'erreur.

## Captures d'écran

<table>
  <tr>
    <td width="62%"><img src="docs/screenshots/verified_fr.png" alt="Carte vérifiée"><br><sub>Carte vérifiée</sub></td>
    <td width="38%"><img src="docs/screenshots/report_fr.png" alt="Rapport PDF remis au monteur ou au labo"><br><sub>Rapport PDF remis au monteur ou au labo</sub></td>
  </tr>
</table>

## Compiler depuis les sources

Nécessite [Rust](https://rustup.rs). Pas besoin de npm.

```
cargo install tauri-cli --version "^2" --locked
cd src-tauri
cargo tauri dev      # lancer
cargo tauri build    # fabriquer les installeurs
```

Chaque Release publiée fabrique automatiquement les fichiers Windows et macOS avec GitHub Actions.

Organisation du projet : `core/` (moteur de copie, hash et rapports, en Rust), `src-tauri/` (application de bureau), `ui/` (interface, HTML/CSS/JS sans framework).

## Apps sœurs

- [Lugus Transfer](https://github.com/tetsujin28/lugus-transfer) : envoyer les rushes d'un ordinateur à l'autre avec un lien et un code, vérifiés à l'arrivée.
- [Bandua MHL Companion](https://github.com/tetsujin28/bandua-mhl-companion) : contrôler les rushes reçus avec leur MHL.
- [Ataecina](https://github.com/tetsujin28/ataecina) : récupérer et réparer les rushes perdus.

## Licence et avertissement

© 2026 Domingo Olmo Martin. Distribué sous [licence MIT](LICENSE).

Bandua est fourni « en l'état », sans aucune garantie. Il vous aide à copier et vérifier vos médias mais ne remplace pas vos propres contrôles ni vos procédures de sauvegarde. L'auteur ne saurait être tenu responsable de toute perte ou corruption de données, ni de tout dommage résultant de l'utilisation du logiciel. **Ne formatez jamais une carte avant d'avoir vérifié que chaque copie est complète et lisible.**
