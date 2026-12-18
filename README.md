# App Contrôle

Application desktop native **100 % Rust + Slint** (64 bits, hors-ligne, sans gestion d'utilisateurs) dédiée au **contrôle rapide, à la correction directe et à l'export officiel** de fichiers texte `.txt` de paie / virement au format fixe **87 caractères**.

---

## Fonctionnalités principales

### Contrôles automatiques
- **Structure fixe 87 caractères** : détection immédiate de toute ligne vide, trop courte ou trop longue (**y compris les espaces vides en fin de ligne**) + bouton de recalage à 87 caractères.
- **RIP / CCP Algérie Poste (20 chiffres)** :
  - Validation stricte sur 20 chiffres.
  - Vérification mathématique de la clé RIP Algérie Poste : `97 - ((compte × 100 + 85) % 97)` (et détection des RIB bancaires hors `00799999`).
- **Net à payer (13 chiffres)** et **Prime de rendement (13 chiffres)** : format numérique strict (2 décimales implicites) et totaux cumulés formatés en DA.
- **NSS / CNAS (strictement 12 chiffres)** :
  - Vérification de la clé CNAS (`99 - somme pondérée`, positions impaires × 2 + positions paires × 1).
- **Nom & Prénom (27 caractères)** : détection des minuscules, accents / caractères non-ASCII, espaces multiples ou en début de champ.
- **Code statut (position 87)** : validation des 3 codes officiels — **`P`** (Permanent), **`D`** (Déterminé), **`I`** (Indéterminé).
- **Contrôles inter-lignes** : détection des **doublons RIP** et **doublons NSS** avec numéros des lignes concernées.

### Édition directe & confort d'utilisation
- **Panneau d'édition directe** à droite : modification champ par champ avec **compteurs de caractères en temps réel** (`RIP / 20`, `Net / 13`, `Prime / 13`, `NSS / 12`, `Statut / 1`, `Nom / 27`) et blocage à l'enregistrement si le RIP/CCP ne contient pas exactement 20 chiffres.
- **Édition brute multi-lignes** de la ligne `.txt` avec alerte immédiate dès que la longueur diffère de 87 caractères.
- **Correction automatique** :
  - Par ligne (`Correction auto`) : corrige la clé RIP, la clé NSS/CNAS, normalise le nom en MAJUSCULES ASCII et recale sur 87 caractères.
  - En masse : `Noms en majuscules` et `Corriger les clés RIP`.
- **Suivi des modifications (hors Auto-save)** : indicateur visuel bleu sur chaque ligne modifiée (`#N *`), badge `Modifiée (non enregistrée)` et compteur global sur le bouton `Enregistrer (N)`.
- **Sauvegarde sécurisée** : `Auto-save` **désactivé par défaut** (activable en 1 clic) + création automatique d'une **copie de sécurité horodatée (`.bak`)** avant la première modification d'un fichier.
- **Recherche rapide & filtres** : filtrage instantané par nom, RIP, NSS, montant, n° de ligne ou message d'erreur (`Toutes`, `Anomalies`, `Erreurs`, `Avert.`, `Valides`).
- **Historique local** : conserve automatiquement les 100 derniers fichiers contrôlés avec réouverture en 1 clic.

### Aperçu, bilan et comparaison mensuelle

- **Aperçu des corrections** — Vérifiez les valeurs avant et après une correction automatique. Les points médians représentent les espaces. Fermer ou appuyer sur Échap abandonne la proposition. Une confirmation applique tout le lot en une seule étape annulable par Ctrl+Z. Si la sauvegarde automatique est active, le fichier est enregistré dès la confirmation. Les corrections groupées ignorent les lignes de longueur incorrecte et préservent les autres champs.
- **Bilan et export** — Le rapport couvre toutes les lignes du fichier en mémoire, y compris les modifications appliquées non enregistrées. Les totaux partiels excluent les montants illisibles. Les anomalies restent consultables et exportables même en présence d’erreurs.
- **Comparer deux mois** — Ouvrez le mois courant, puis sélectionnez le fichier texte du mois précédent. La comparaison utilise les NSS valides et uniques sur les lignes de 87 caractères. Les NSS en double sont écartés des deux côtés. Vérifiez les arrivées et les absences si des NSS ont été corrigés ou exclus. Les totaux incluent tous les montants lisibles, même ceux des lignes sans correspondance.
- **Télécharger le bilan Excel** — Enregistre le détail affiché dans un classeur local. Ce fichier peut contenir des données de paie et des identifiants personnels.

### Export officiel (A4 Paysage)
Depuis **Bilan et export** puis **Options d’export**, génération au modèle officiel bilingue (**Français + Arabe RTL**, *Ministère des Finances — Direction Générale du Trésor et de la Comptabilité*, tableau à 7 colonnes, pagination `Page X / Y`, ligne `TOTAL` optionnelle) :
- **PDF (`.pdf`)** : A4 Paysage vectoriel avec mise en forme arabe RTL.
- **Excel (`.xlsx`)** : classeur natif formaté pour impression A4 Paysage avec formules `=SUM(...)`.
- **Rapport d'anomalies (`.csv`)** : export complet des erreurs et avertissements.

---

## Format de fichier `.txt` attendu (87 caractères)

| Position | Longueur | Champ | Exemple |
|---|---:|---|---|
| `1` | 1 | Préfixe | `*` |
| `2..21` | 20 | RIP / CCP | `00799999001971792344` |
| `22..34` | 13 | Net à payer (centimes) | `0000008754448` (`87 544,48 DA`) |
| `35..47` | 13 | Prime de rendement (centimes) | `0000003768645` (`37 686,45 DA`) |
| `48..59` | 12 | NSS / CNAS | `951728004839` |
| `60..86` | 27 | Nom & Prénom (espaces à droite) | `NOM PRENOM                 ` |
| `87` | 1 | Statut (`P`, `D` ou `I`) | `P` |

Encodage accepté en lecture : **UTF-8** ou **Windows-1252 / ANSI**. Écriture normalisée en **CRLF (`\r\n`)**.

---

## Configuration minimale & compatibilité OS

### Poste utilisateur (`app_controle.exe`)
- **Système d'exploitation** : **Windows 10** (1809+) ou **Windows 11** — **64 bits (`x86_64`)** *(également compatible Windows Server 2019 / 2022 64 bits)*.
- **Processeur / RAM / Disque** : x64, 2 Go RAM min. (~50–150 Mo utilisés), 30 Mo d'espace libre.
- **Écran** : minimum `1080 × 680` (recommandé `1366 × 768` ou Full HD).
- **Réseau & droits** : **100 % hors-ligne**, fonctionne sans droits administrateur.
- **Dépendances** :
  - Aucune pour le contrôle, l'édition, Excel (`.xlsx`) et CSV.
  - **Microsoft Edge** (intégré à Windows 10/11) ou **Google Chrome** requis uniquement pour l'export **PDF**.
  - `Microsoft Visual C++ Redistributable 2015–2022 (x64)` si absent sur le poste.
- **Stockage local** : `%LOCALAPPDATA%\AppControle\AppControle\data\` (`history.json` et dossier `backups\`).

### Compilation depuis les sources
- **Rust / Cargo** (toolchain `x86_64-pc-windows-msvc`)
- **Visual Studio Build Tools** (*Développement Desktop en C++* + SDK Windows)

```powershell
# Lancer les tests unitaires
cargo test

# Compiler l'exécutable optimisé
cargo build --release

# Exécuter (avec ou sans fichier en argument)
.\target\release\app_controle.exe
.\target\release\app_controle.exe "C:\chemin\vers\fichier.txt"
```

---

## Version spéciale Windows 7 (Feuille de route — Option 3)

La version principale **Rust (≥ 1.78) + Slint 1.19** cible exclusivement **Windows 10 / 11 (64 bits)**, car les versions modernes de Rust et Slint s'appuient sur des API système absentes de Windows 7.

Pour les postes administratifs encore sous **Windows 7 SP1 (32 ou 64 bits)**, une **version spéciale dédiée (`win7-edition`)** est prévue selon l'**Option 3** :

- **Stack retenue** : **C# WinForms (.NET Framework 4.8)** *(ou **Go 1.20**)* — fonctionne nativement de **Windows 7 SP1** jusqu'à **Windows 11** sans dépendance moderne ni erreur de DLL manquante.
- **Parité fonctionnelle garantie** :
  - Même moteur de contrôle 87 caractères (longueur + espaces vides, clé RIP Algérie Poste, clé NSS/CNAS `99 - somme pondérée`, statuts `P` / `D` / `I`, doublons RIP/NSS, normalisation MAJUSCULES ASCII).
  - Même édition directe par champs avec compteurs de caractères et suivi des lignes modifiées (`Auto-save` désactivé par défaut + backups `.bak`).
  - Export **Excel (`.xlsx`)**, **CSV** et **PDF A4 Paysage** compatible Windows 7 (sans dépendre d'Edge `--headless=new`).
- **Organisation recommandée** : branche dédiée `win7-edition` ou sous-projet séparé afin de ne pas contraindre l'évolution de la version principale Rust + Slint.
