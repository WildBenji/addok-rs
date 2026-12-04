# Guide d'utilisation d'addok-rs

addok-rs géocode des adresses françaises, par fichiers entiers ou une à une, et retrouve l'adresse d'une position, à partir de la Base Adresse Nationale (BAN). Ce guide explique comment l'installer, construire son index, géocoder des fichiers, faire tourner le serveur et le mettre en production. Pour savoir ce qu'est addok-rs et ce qu'il change par rapport à addok, voir le [README](README.md).

## Sommaire

1. [Choisir son mode d'utilisation](#1-choisir-son-mode-dutilisation)
2. [Installer](#2-installer)
3. [Construire l'index](#3-construire-lindex)
4. [Géocoder un fichier en local : `addok-cli batch`](#4-géocoder-un-fichier-en-local--addok-cli-batch)
5. [Faire tourner le serveur : `addok-cli serve`](#5-faire-tourner-le-serveur--addok-cli-serve)
6. [Référence de l'API HTTP](#6-référence-de-lapi-http)
7. [Exemples de clients](#7-exemples-de-clients)
8. [Lire les résultats](#8-lire-les-résultats)
9. [Mettre à jour la BAN](#9-mettre-à-jour-la-ban)
10. [Mettre en production](#10-mettre-en-production)
11. [Passer d'addok à addok-rs](#11-passer-daddok-à-addok-rs)
12. [Dépannage](#12-dépannage)
13. [Limites actuelles](#13-limites-actuelles)

---

## 1. Choisir son mode d'utilisation

addok-rs est un seul programme, `addok-cli`, avec cinq commandes :

| Commande | Rôle |
|---|---|
| `addok-cli build` | Construit l'index à partir de l'export de la BAN : environ 90 s, un fichier de 1,94 Go. |
| `addok-cli batch` | Géocode un fichier entier, Parquet ou CSV, sur tous les cœurs, sans serveur. |
| `addok-cli reverse` | Trouve l'adresse de chaque position d'un fichier, Parquet ou CSV, sans serveur. |
| `addok-cli serve` | Sert l'index en HTTP, sur le port 7878 comme addok. |
| `addok-cli export` | Écrit tous les numéros de l'index en Parquet, avec les valeurs que rend `batch`. |

Quel que soit le mode, il faut d'abord [construire l'index](#3-construire-lindex). Ensuite :

| Besoin | Solution |
|---|---|
| Géocoder un fichier sur la machine où il se trouve | [`addok-cli batch`](#4-géocoder-un-fichier-en-local--addok-cli-batch) : ni réseau, ni découpage à gérer |
| Offrir le géocodage à d'autres programmes ou d'autres machines | [`addok-cli serve`](#5-faire-tourner-le-serveur--addok-cli-serve), avec [`/batch`](#post-batch) |
| Chercher une adresse à la fois depuis une application | [`addok-cli serve`](#5-faire-tourner-le-serveur--addok-cli-serve), avec [`GET /search`](#get-search) |
| Trouver l'adresse d'une position (géocodage inverse) | [`addok-cli reverse`](#géocodage-inverse--addok-cli-reverse) pour un fichier, ou [`GET /reverse`](#get-reverse), [`/reverse/csv`](#post-reversecsv) et [`/reverse/batch`](#post-reversebatch) |
| Remplacer un addok existant sans toucher à ses clients | [`addok-cli serve`](#5-faire-tourner-le-serveur--addok-cli-serve), avec [`/search/csv`](#post-searchcsv) (voir [Passer d'addok à addok-rs](#11-passer-daddok-à-addok-rs)) |

---

## 2. Installer

### Avec l'image Docker (recommandé)

L'image est publiée sur le GitHub Container Registry pour **linux/amd64** et **linux/arm64**. Elle ne contient que le binaire et les deux bibliothèques qu'il utilise (glibc et libgcc, sur une base Debian « distroless », sans shell ni gestionnaire de paquets), et tourne sous un utilisateur sans privilèges.

```sh
docker pull ghcr.io/wildbenji/addok-rs
```

- **`latest`** désigne la dernière version publiée.
- **`X.Y.Z`** désigne une version précise, et **`X.Y`** la dernière version corrective d'une version mineure. En production, épinglez une version : l'index d'une version plus ancienne peut devoir être reconstruit (voir [Après une mise à jour d'addok-rs](#après-une-mise-à-jour-daddok-rs)).

Par défaut, l'image lance `addok-cli serve /data/ban.addok`. Pour les autres commandes, il faut remplacer le point d'entrée : `--entrypoint addok-cli`.

### Depuis les sources

Il faut **Rust stable**, installé avec [rustup](https://rustup.rs). Le fichier `rust-toolchain.toml` du dépôt sélectionne la bonne chaîne d'outils tout seul.

```sh
git clone https://github.com/WildBenji/addok-rs.git
cd addok-rs
cargo build --release
```

La première compilation prend quelques minutes : le binaire est optimisé à l'édition de liens, ce qui le rend plus rapide de 3 à 4 % sur un cœur. Le binaire se trouve dans `target/release/addok-cli`. Il est autonome : on peut le copier où l'on veut, avec le fichier d'index. Lancé sans argument, il affiche toutes ses options ; `addok-cli --version` donne sa version.

Dans la suite, `addok-cli` désigne ce binaire.

### Ressources nécessaires

| | Construction de l'index | Géocodage |
|---|---|---|
| **Mémoire** | environ 3 Go (pic mesuré : 2,7 Go), 3,4 Go avec [`--numbers`](#lancienne-commune-propre-à-chaque-numéro----numbers) | de quoi garder en cache l'essentiel de l'index (1,94 Go), en plus du reste |
| **Disque** | 1,3 Go pour l'export de la BAN (0,9 Go de plus avec `--numbers`), 1,9 Go pour l'index | 1,9 Go pour l'index |
| **Cœurs** | un seul | tous ceux disponibles, ou `--cores N` |

Prévoyez le double de place pour l'index pendant une mise à jour : l'ancien reste en place jusqu'à la fin de la construction du nouveau.

`addok-cli batch` garde en mémoire tout le fichier et ses résultats : comptez au plus 1,6 Ko par ligne en plus de l'index (3 Go mesurés en pointe pour un million de lignes, index compris, soit de l'ordre de 12 Go pour 7,7 millions). Pour un fichier plus gros que la mémoire disponible, découpez-le en morceaux géocodés l'un après l'autre.

---

## 3. Construire l'index

L'index est un fichier unique qu'addok-rs construit à partir de l'**export Addok de la BAN**. La BAN le republie chaque nuit sur data.gouv.fr. Il couvre la France entière, outre-mer compris.

### Télécharger l'export

```sh
curl -LO https://adresse.data.gouv.fr/data/ban/adresses/latest/addok/adresses-addok-france.ndjson.gz
```

Le fichier fait environ 1,3 Go. Les éditions précédentes sont dans le [répertoire Addok de la BAN](https://adresse.data.gouv.fr/data/ban/adresses/latest/addok).

> ℹ️ L'archive « prête à l'emploi » que la BAN publie pour addok (`addok.db`, `dump.rdb`) ne sert pas : addok-rs construit son propre index à partir de l'export NDJSON.

### Lancer la construction

```sh
addok-cli build adresses-addok-france.ndjson.gz ban.addok
```

Avec Docker, depuis le dossier qui contient l'export :

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/data" --entrypoint addok-cli \
  ghcr.io/wildbenji/addok-rs build /data/adresses-addok-france.ndjson.gz /data/ban.addok
```

L'option `--user` fait écrire l'index sous votre utilisateur plutôt que sous celui de l'image. La construction affiche :

```
ban.addok: 1.95 GB in 45 sections, written in 84s
```

- **L'export peut être compressé ou non :** `build` lit le `.ndjson.gz` tel quel, ou un `.ndjson` décompressé.
- **La construction utilise un seul cœur** et dure environ une minute et demie.
- **L'index en place n'est jamais abîmé.** Le nouveau est d'abord écrit à côté, dans `ban.addok.partial`, puis renommé d'un coup sur `ban.addok`. Si la construction échoue (ligne illisible, disque plein), l'ancien index reste intact et le fichier partiel est supprimé.
- **Un serveur en cours d'exécution n'est pas perturbé** par une reconstruction de son propre fichier : il garde l'ancien index jusqu'à son redémarrage (voir [Mettre à jour la BAN](#9-mettre-à-jour-la-ban)).

### L'ancienne commune propre à chaque numéro : `--numbers`

Dans une commune nouvelle, l'export Addok donne à tous les numéros d'une voie l'ancienne commune (commune déléguée) de sa première adresse. Une voie qui traverse deux anciennes communes donne donc à une partie de ses numéros la mauvaise.

L'export CSV de la BAN, lui, donne à chaque numéro sa propre ancienne commune. Avec `--numbers`, la construction le lit en plus de l'export Addok :

```sh
curl -LO https://adresse.data.gouv.fr/data/ban/adresses/latest/csv/adresses-france.csv.gz
addok-cli build adresses-addok-france.ndjson.gz ban.addok --numbers adresses-france.csv.gz
```

Prenez les deux fichiers de la même nuit. La construction affiche en plus le nombre de numéros lus :

```
adresses-france.csv.gz: 26084804 house numbers in 64s
```

- **Ce qui change :** une réponse de type `housenumber` donne le code et le nom de l'ancienne commune du numéro (`result_oldcitycode`, `result_oldcity`), là où ils diffèrent de ceux de la voie. Sur la BAN du 24 novembre 2026, c'est le cas de 19 178 numéros. Là où la position du numéro tombe dans le contour officiel d'une ancienne commune, c'est celle du CSV dans 94 % des cas.
- **Ce qui ne change pas :** le score, le classement, les filtres, le libellé et tous les autres champs. Les voies, les lieux-dits et les communes répondent comme avant.
- **Le code postal reste celui de la voie, volontairement.** Le CSV donne aussi un code postal par numéro, mais comparé aux codes postaux que déclarent les entreprises aux mêmes adresses (SIRENE), il n'est juste qu'une fois sur deux environ là où les deux exports divergent. Sa source n'est plus mise à jour depuis 2023, et le géocodeur de l'État répond lui aussi le code postal de la voie.
- **Sans `--numbers`,** l'index répond comme addok.
- **Le coût :** environ 75 s de construction en plus, dont 64 s de lecture du CSV, 3,4 Go de mémoire au lieu de 3, et un index plus gros de 0,26 Mo. Le géocodage n'est pas plus lent.

### Après une mise à jour d'addok-rs

Le format de l'index peut changer d'une version à l'autre. Un index construit par une autre version est alors refusé avec un message explicite :

```
ban.addok: index format version 1; this build reads version 2; rebuild it with `addok-cli build`
```

ou, pour une section ajoutée :

```
ban.addok: index without a GeohashCells section: written by an older addok-rs, or damaged; rebuild it with `addok-cli build`
```

Il suffit de relancer `addok-cli build`. C'est le cas en passant d'une version antérieure à 0.11 (l'index y a gagné les cellules géographiques de la [recherche autour d'un point](#chercher-autour-dun-point) et du [géocodage inverse](#géocodage-inverse--addok-cli-reverse)), et en passant à cette version, qui donne à l'index l'[ancienne commune propre à chaque numéro](#lancienne-commune-propre-à-chaque-numéro----numbers).

---

## 4. Géocoder un fichier en local : `addok-cli batch`

C'est la façon la plus simple et la plus rapide de géocoder un fichier : pas de serveur, pas de réseau, tous les cœurs de la machine.

```sh
addok-cli batch ban.addok adresses.parquet geocodees.parquet --columns adresse,ville,code_postal
```

```
ban.addok: 2464369 documents, opened in 112.2µs
geocodees.parquet: 100000 rows geocoded in 2.2 s, 44745 rows/s
```

Avec Docker, depuis le dossier qui contient l'index et le fichier :

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/data" --entrypoint addok-cli \
  ghcr.io/wildbenji/addok-rs batch /data/ban.addok /data/adresses.parquet /data/geocodees.parquet \
  --columns adresse,ville,code_postal
```

Le fichier de sortie reprend **toutes les lignes et toutes les colonnes** du fichier d'entrée, dans le même ordre, et y ajoute les [colonnes de résultat](#8-lire-les-résultats).

### Options

| Option | Rôle | Par défaut |
|---|---|---|
| `--columns A,B,C` | Les colonnes qui forment la requête, jointes dans cet ordre avec une espace | toutes les colonnes |
| `--input-format FORMAT` | `parquet` ou `csv` | d'après l'extension du fichier d'entrée |
| `--output-format FORMAT` | `parquet` ou `csv` | d'après l'extension du fichier de sortie |
| `--input-delimiter C` | Séparateur du CSV d'entrée, un caractère | `;` |
| `--output-delimiter C` | Séparateur du CSV de sortie, un caractère | `;` |
| `--min-score X` | Score arrondi qu'un résultat doit dépasser pour être retenu | `0.5` |
| `--postcode-fallback on` | Le [repli sur la commune](#code-postal-faux--le-repli-sur-la-commune) quand le code postal est faux | désactivé |
| `--plain-number on` | Le [numéro sans complément](#numéro-sans-complément--plain_number) : `12` pour `12 BIS` quand la BAN n'a pas le 12 bis | désactivé |
| `--limit N` | Nombre de résultats [cherchés pour chaque ligne](#scores-non-arrondis-et-nombre-de-résultats--round_scores-limit), de 1 à 100 | `3` |
| `--round-scores off` | Écrit les [scores sans les arrondir](#scores-non-arrondis-et-nombre-de-résultats--round_scores-limit) | scores arrondis à deux décimales |
| `--result-columns A,B` | Ajoute le [numéro découpé](#le-numéro-découpé--numéro-complément-forme-courte) : `result_num`, `result_num_complement`, `result_num_complement_short` | aucune |
| `--filters F=COL,F=COL` | [Filtre](#filtrer-les-résultats) chaque ligne par la valeur de la colonne `COL`, pour chaque filtre `F` : `type`, `citycode` ou `postcode` | aucun |
| `--lat COL --lon COL` | [Cherche chaque ligne autour du point](#chercher-autour-dun-point) que donnent ces deux colonnes | aucun point |
| `--cores N` | Nombre de cœurs à utiliser, de 1 au nombre disponible | tous |

Les extensions reconnues sont `.parquet` et `.pq` pour Parquet, `.csv` et `.txt` pour CSV. Pour tout autre nom, il faut préciser `--input-format` ou `--output-format`.

### Exemples

```sh
# Parquet vers Parquet : le cas courant
addok-cli batch ban.addok adresses.parquet geocodees.parquet --columns adresse,ville,code_postal

# CSV séparé par des points-virgules vers Parquet
addok-cli batch ban.addok adresses.csv geocodees.parquet --columns adresse,ville,cp

# Parquet vers CSV séparé par des virgules
addok-cli batch ban.addok adresses.parquet geocodees.csv --columns adresse,ville,code_postal --output-delimiter ,

# Sur 4 cœurs seulement, pour laisser de la place au reste de la machine
addok-cli batch ban.addok adresses.parquet geocodees.parquet --columns adresse,ville,code_postal --cores 4
```

### Choisir les colonnes de la requête

La requête d'une ligne est la **jointure, avec une espace, des colonnes données à `--columns`**, dans leur ordre. Une valeur vide ou nulle compte pour une chaîne vide. C'est exactement ce que fait addok-csv.

- **L'ordre recommandé est adresse, ville, code postal.** C'est celui sur lequel les réponses ont été comparées à celles d'addok.
- **Une ville ou un code postal manquant n'empêche pas le géocodage.** L'adresse est complétée à partir de la BAN (voir [Lire les résultats](#compléter-les-adresses-incomplètes)).
- **Les noms de colonnes ne peuvent pas contenir de virgule** avec `--columns`. L'interface HTTP n'a pas cette limite, chaque colonne y étant un champ distinct.
- **Les colonnes Parquet non textuelles** (un code postal stocké en entier, par exemple) sont converties en texte. Un code postal stocké en entier a cependant perdu son zéro initial (`1400` au lieu de `01400`) ; mieux vaut le garder en texte.

### Formats

- **Parquet :** les colonnes d'entrée gardent leur type (un identifiant entier reste entier), et le fichier de sortie est compressé en zstd.
- **CSV en entrée :** UTF-8, avec ou sans marque d'ordre d'octets (BOM). La première ligne donne les noms de colonnes. Les champs entre guillemets peuvent contenir le séparateur ou des sauts de ligne. Toutes les colonnes sont lues comme du texte ; le CSV ne sait pas distinguer une valeur vide d'une valeur nulle.
- **CSV en sortie :** UTF-8 sans BOM, une ligne d'en-tête, guillemets seulement quand c'est nécessaire, fins de ligne `\n`.

### Géocodage inverse : `addok-cli reverse`

`addok-cli reverse` trouve l'adresse la plus proche de chaque position d'un fichier, comme le `/reverse/csv` d'addok-csv, sans serveur :

```sh
addok-cli reverse ban.addok positions.parquet adresses.parquet
addok-cli reverse ban.addok positions.csv adresses.csv --lat y --lon x --nearest on
```

- **La position** est lue dans les colonnes que trouve addok-csv : `latitude` ou `lat`, puis `longitude`, `lon`, `lng` ou `long`. `--lat` et `--lon` en nomment d'autres. Une colonne numérique Parquet est lue telle quelle, une colonne texte comme un nombre.
- **Une ligne sans position,** ou dont la position n'est pas faite de nombres, reste sans résultat, comme dans addok-csv. Une latitude hors de [-90, 90) fait refuser le fichier, en nommant sa ligne.
- **Les colonnes de résultat** sont celles de `/reverse/csv` : `result_latitude`, `result_longitude`, `result_label`, `result_distance` (en mètres entiers), `result_type`, `result_id`, `result_housenumber`, puis les champs de l'adresse. En Parquet, coordonnées et distance sont des nombres, et une ligne sans résultat a des cellules nulles.
- **`--nearest on`** cherche l'[adresse la plus proche](#ladresse-la-plus-proche--nearest), où qu'elle soit dans le rayon `--radius` (en mètres, 5 000 par défaut, 10 000 au plus), là où addok ne cherche qu'aux alentours immédiats.
- **`--filters`**, les formats, les séparateurs et `--cores` s'emploient comme pour `addok-cli batch`.

### Exporter tous les numéros : `addok-cli export`

`addok-cli export` écrit une ligne par numéro de l'index, avec les valeurs exactes que `addok-cli batch` rend quand il trouve ce numéro. C'est utile pour des adresses qu'on n'a pas besoin de géocoder, mais qui doivent se lire comme une adresse géocodée :

```sh
addok-cli export ban.addok numeros.parquet
```

- **Les colonnes** portent les noms et les types de `batch` : `result_id`, `result_housenumber`, `result_num`, `result_num_complement`, `result_num_complement_short`, `result_name` (la voie), `result_postcode`, `result_citycode`, `result_city`, `result_oldcitycode`, `result_oldcity`, `result_context`, `result_district`, `latitude` et `longitude` (des nombres), plus `result_ban_id`, l'identifiant `banId` du numéro, que `batch` ne donne pas. Les valeurs sont celles de `batch`, casse comprise, et vides là où `batch` les laisse vides.
- **Les numéros** sont ceux que l'index garde : tous ceux qu'une recherche ou un géocodage inverse peut rendre. Quand deux numéros d'une voie s'écrivent de façon équivalente (`2B` et `2bis`), seul celui que rend la recherche est écrit.
- **Les lignes** sont triées par `result_id`. Sur l'index national, chaque identifiant n'y figure qu'une fois.
- **Avec `--numbers`** à la construction, chaque numéro porte son ancienne commune propre, comme dans les réponses de `batch`.
- **Le format** est Parquet, compressé en zstd. Sur l'index national, 26,1 millions de lignes s'écrivent en une minute environ, sur un cœur, pour un fichier d'un peu moins de 1 Go.
- **L'export vaut pour l'index** sur lequel il est fait : après une reconstruction, on le refait.

---

## 5. Faire tourner le serveur : `addok-cli serve`

```sh
addok-cli serve ban.addok --host 0.0.0.0 --port 7878
```

```
ban.addok: 2464369 documents, opened in 42.0µs
Serving HTTP on 0.0.0.0:7878, on 8 cores…
```

| Option | Rôle | Par défaut |
|---|---|---|
| `--host HOST` | Adresse d'écoute (`0.0.0.0` pour être joignable depuis d'autres machines ou conteneurs) | `127.0.0.1` |
| `--port PORT` | Port d'écoute | `7878`, comme addok |
| `--cores N` | Nombre de cœurs pour géocoder, de 1 au nombre disponible | tous |

- **Le démarrage est instantané :** l'index est projeté en mémoire, pas chargé. Les premières requêtes sont un peu plus lentes, le temps que le système mette l'index en cache.
- **L'arrêt se fait avec `Ctrl-C`, ou le signal SIGTERM** (`kill`, systemd, `docker stop`). Le serveur finit les requêtes en cours avant de s'arrêter.
- **Chaque requête est traitée sur un cœur,** ses lignes dans l'ordre, et au plus `--cores` requêtes sont traitées en même temps ; les suivantes attendent leur tour. Pour occuper tous les cœurs, un client doit donc envoyer plusieurs requêtes à la fois (voir [Exemples de clients](#7-exemples-de-clients)).
- **Dans un conteneur limité à quelques CPU,** addok-rs voit cette limite : c'est elle qui sert de défaut et de maximum pour `--cores`.

### Avec Docker

Le dossier monté sur `/data` doit contenir l'index sous le nom `ban.addok`. La lecture seule (`:ro`) suffit.

```sh
docker run -d --name addok-rs --restart unless-stopped \
  -p 7878:7878 -v /chemin/vers/le/dossier:/data:ro \
  ghcr.io/wildbenji/addok-rs
```

Avec docker compose :

```yaml
services:
  addok-rs:
    image: ghcr.io/wildbenji/addok-rs:latest   # en production, une version précise
    ports:
      - "7878:7878"
    volumes:
      - ./index:/data:ro
    restart: unless-stopped
    # command: ["--cores", "4"]   # par défaut : tous les cœurs du conteneur
```

- **Les cœurs :** par défaut, tous ceux que le conteneur peut utiliser, limite `--cpus` comprise. Tout argument placé après le nom de l'image s'ajoute à `serve`, donc `docker run … ghcr.io/wildbenji/addok-rs --cores 4` en prend 4.
- **Un autre nom d'index :** remplacer la commande, par exemple `docker run … --entrypoint addok-cli ghcr.io/wildbenji/addok-rs serve /data/autre.addok --host 0.0.0.0`.
- **La mémoire :** l'image n'en fixe aucune limite. L'index (1,94 Go) est projeté en mémoire, et le système garde en cache ce qu'il en lit, jusqu'à environ 1,9 Go en charge. Si le conteneur a une limite mémoire, prévoyez de quoi garder l'index en cache en plus du reste : sous la limite, le système l'évince, et chaque recherche attend alors le disque.
- **L'arrêt :** `docker stop` arrête le serveur proprement, après les requêtes en cours.
- **Pas de `HEALTHCHECK` dans l'image,** qui n'a pas curl : interrogez [`/health`](#get-health) depuis l'extérieur.
- **Construire l'image soi-même :** `docker build -t addok-rs .` à la racine du dépôt, sans BuildKit ni buildx, pour l'architecture de la machine.

---

## 6. Référence de l'API HTTP

| Point d'entrée | Rôle |
|---|---|
| [`POST /batch`](#post-batch) | Géocode un fichier Parquet ou CSV et le rend en Parquet ou CSV. L'interface à privilégier. |
| [`POST /search/csv`](#post-searchcsv) | Le point d'entrée d'addok-csv, à l'octet près, pour les clients d'addok existants. |
| [`GET /search`](#get-search) | Le point d'entrée JSON d'addok : une adresse par requête, les résultats en GeoJSON. |
| [`POST /reverse/batch`](#post-reversebatch) | L'adresse de chaque position d'un fichier Parquet ou CSV, rendu en Parquet ou CSV. |
| [`POST /reverse/csv`](#post-reversecsv) | Le géocodage inverse d'addok-csv, pour les clients d'addok existants. |
| [`GET /reverse`](#get-reverse) | Le géocodage inverse d'addok : une position par requête, les adresses les plus proches en GeoJSON. |
| [`GET /health`](#get-health) | Dit si le serveur répond, avec l'index chargé et la version. |

Les points d'entrée qui reçoivent un fichier reçoivent un formulaire `multipart/form-data` : le fichier dans le champ `data`, et chaque paramètre dans son propre champ. Seuls les champs du formulaire comptent : les paramètres passés dans l'URL sont ignorés, comme dans addok-csv.

### `POST /batch`

`POST /batch` fait la même chose que [`addok-cli batch`](#4-géocoder-un-fichier-en-local--addok-cli-batch), à travers HTTP.

| Champ | Rôle | Par défaut |
|---|---|---|
| `data` | Le fichier à géocoder (obligatoire) | — |
| `columns` | Une colonne de la requête ; répéter le champ pour chaque colonne, dans l'ordre | toutes les colonnes |
| `input_format` | `parquet` ou `csv` | d'après l'extension du nom de fichier envoyé |
| `output_format` | `parquet` ou `csv` | le format d'entrée |
| `input_delimiter` | Séparateur du CSV d'entrée | `;` |
| `output_delimiter` | Séparateur du CSV de sortie | `;` |
| `min_score` | Score arrondi qu'un résultat doit dépasser | `0.5` |
| `postcode_fallback` | `1` pour le [repli sur la commune](#code-postal-faux--le-repli-sur-la-commune) (`true`, `on` et `yes` valent aussi) | désactivé |
| `plain_number` | `1` pour le [numéro sans complément](#numéro-sans-complément--plain_number) (`true`, `on` et `yes` valent aussi) | désactivé |
| `limit` | Nombre de résultats [cherchés pour chaque ligne](#scores-non-arrondis-et-nombre-de-résultats--round_scores-limit), de 1 à 100 | `3` |
| `round_scores` | `0` pour écrire les [scores sans les arrondir](#scores-non-arrondis-et-nombre-de-résultats--round_scores-limit) (`false`, `off` et `no` valent aussi) | scores arrondis à deux décimales |
| `result_columns` | Une colonne de résultat en plus ; répéter le champ pour chacune : `result_num`, `result_num_complement`, `result_num_complement_short` ([numéro découpé](#le-numéro-découpé--numéro-complément-forme-courte)). Les autres noms sont ignorés | aucune |
| `type`, `citycode`, `postcode` | Le nom d'une colonne dont la valeur [filtre](#filtrer-les-résultats) chaque ligne | aucun filtre |
| `lat`, `lon` | Le nom des colonnes du [point autour duquel chercher](#chercher-autour-dun-point) chaque ligne | aucun point |

**La réponse** est le fichier géocodé, en `application/vnd.apache.parquet` ou en `text/csv; charset=utf-8`, proposé sous le nom `<nom-envoyé>.geocoded.parquet` (ou `.csv`).

- **Une requête trop longue ne fait pas échouer le fichier.** Au-delà de 200 caractères, elle est refusée par le moteur, comme dans addok, mais seule sa ligne reste sans résultat. La réponse le signale par l'en-tête [`X-Addok-Warning`](#len-tête-x-addok-warning).
- **Les résultats prennent la place des colonnes homonymes.** Si le fichier d'entrée contient déjà une colonne portant le nom d'une colonne de résultat (`result_label`, par exemple), elle est remplacée.

### `POST /reverse/batch`

`POST /reverse/batch` fait la même chose qu'[`addok-cli reverse`](#géocodage-inverse--addok-cli-reverse), à travers HTTP. Il prend le fichier dans `data`, et les champs `input_format`, `output_format`, `input_delimiter` et `output_delimiter` de [`/batch`](#post-batch), ainsi que :

| Champ | Rôle | Par défaut |
|---|---|---|
| `lat`, `lon` | Les colonnes de la position | `latitude` ou `lat`, puis `longitude`, `lon`, `lng` ou `long` |
| `nearest` | `1` pour l'[adresse la plus proche](#ladresse-la-plus-proche--nearest) dans le rayon | désactivé |
| `radius` | Le rayon de `nearest`, en mètres, jusqu'à 10 000 | `5000` |
| `type`, `citycode`, `postcode` | Le nom d'une colonne dont la valeur [filtre](#filtrer-les-résultats) chaque ligne | aucun filtre |

**La réponse** est le fichier, chaque ligne suivie des colonnes de résultat de `/reverse/csv`, typées en Parquet, proposé sous le nom `<nom-envoyé>.geocoded.parquet` (ou `.csv`).

### `POST /search/csv`

`POST /search/csv` reproduit **à l'octet près** le point d'entrée d'addok-csv 1.1.0, trois défauts en moins ([ci-dessous](#trois-défauts-daddok-csv-corrigés)). Il existe pour que les clients d'addok passent à addok-rs en changeant seulement l'URL. Pour un nouveau client, préférez [`/batch`](#post-batch).

| Champ | Rôle | Par défaut |
|---|---|---|
| `data` | Le fichier CSV (obligatoire) | — |
| `columns` | Une colonne de la requête ; répéter le champ pour chaque colonne | toutes les colonnes |
| `delimiter` | Séparateur du CSV, un caractère | détecté automatiquement |
| `quote` | Caractère de guillemet | détecté automatiquement |
| `encoding` | `utf-8` ou `utf-8-sig` | `utf-8-sig` |
| `min_score` | Score arrondi qu'un résultat doit dépasser | `0.5` |
| `with_bom` | `true` pour ajouter une marque d'ordre d'octets en tête de réponse | `false` |
| `postcode_fallback` | `1` pour le [repli sur la commune](#code-postal-faux--le-repli-sur-la-commune) (propre à addok-rs) | désactivé |
| `plain_number` | `1` pour le [numéro sans complément](#numéro-sans-complément--plain_number) (propre à addok-rs) | désactivé |
| `limit` | Nombre de résultats [cherchés pour chaque ligne](#scores-non-arrondis-et-nombre-de-résultats--round_scores-limit), de 1 à 100 (propre à addok-rs) | `3`, comme addok-csv |
| `round_scores` | `0` pour écrire les [scores sans les arrondir](#scores-non-arrondis-et-nombre-de-résultats--round_scores-limit) (propre à addok-rs) | scores arrondis à deux décimales, comme addok-csv |
| `result_columns` | Comme dans `/batch` : seuls `result_num`, `result_num_complement` et `result_num_complement_short` ajoutent une colonne, après les 16 d'addok-csv (propre à addok-rs). Les autres noms ne changent rien, comme dans addok-csv | aucune |
| `type`, `citycode`, `postcode` | Le nom d'une colonne dont la valeur [filtre](#filtrer-les-résultats) chaque ligne, comme dans addok-csv | aucun filtre |
| `lat`, `lon` | Le nom des colonnes du [point autour duquel chercher](#chercher-autour-dun-point) chaque ligne, comme dans addok-csv | aucun point |

**La réponse :**

- **Le fichier d'entrée, colonnes et lignes dans le même ordre,** suivi des 16 colonnes de résultat (voir [Lire les résultats](#8-lire-les-résultats)).
- **Tout est en texte :** une ligne sans résultat a des cellules de résultat vides.
- **Le format reste celui d'addok-csv :** le même séparateur et le même guillemet que l'entrée, des fins de ligne `\r\n`, et une marque d'ordre d'octets en tête (l'encodage `utf-8-sig` par défaut l'ajoute toujours). Les nombres sont écrits comme Python les écrit (`0.9`, `46.124404`). Si aucun séparateur n'a pu être deviné, la réponse met chaque champ entre guillemets et finit ses lignes par `\n`, comme addok-csv.

#### Trois défauts d'addok-csv, corrigés

`/search/csv` reproduit addok-csv en tout, sauf trois défauts de son transport, corrigés plutôt que reproduits :

- **Le séparateur mal deviné.** addok-csv devine le séparateur en analysant tout le fichier, et se trompe parfois : une adresse comme `2 RUE L 'EST ' B` lui fait prendre l'espace pour séparateur et l'apostrophe pour guillemet. Il refuse alors la requête avec une erreur 400 (`Cannot found column 'adresse' in columns ['adresse,ville,code_postal']`), ce qui arrive à environ **une requête sur cent** sur des données réelles. addok-rs devine comme lui, mais quand l'en-tête ainsi lu ne contient pas les colonnes demandées, il relit le fichier avec les séparateurs usuels (`,`, `;`, tabulation, `|`) et le guillemet `"`, et garde le premier qui les trouve. Partout où addok-csv lisait juste, rien ne change.
- **La colonne `result_street`,** qu'addok-csv écrit toujours vide (aucun document de la BAN ne porte de rue), n'est plus écrite.
- **Une ligne trop longue ne fait plus échouer toute la requête.** addok refuse une requête de plus de 200 caractères, et addok-csv refuse alors le fichier entier (erreur 413) : une seule ligne de texte parasite coûtait leur résultat à toutes les autres. Désormais, cette ligne reste sans résultat, les autres sont géocodées, et l'en-tête [`X-Addok-Warning`](#len-tête-x-addok-warning) la signale.

#### Les filtres, qu'addok-csv 1.1.0 n'applique plus

Avec addok 1.3.2, addok-csv 1.1.0 échoue dès qu'on lui passe un filtre. addok-rs applique les filtres comme addok-csv l'entend : chaque champ nomme une colonne, dont la valeur filtre sa ligne (voir [Filtrer les résultats](#filtrer-les-résultats)).

### `POST /reverse/csv`

`POST /reverse/csv` reproduit le point d'entrée de géocodage inverse d'addok-csv 1.1.0 : chaque ligne du fichier reçoit l'adresse la plus proche de sa position, lue dans ses colonnes `latitude` ou `lat`, et `longitude`, `lon`, `lng` ou `long`. Il prend les champs `data`, `columns`, `delimiter`, `quote`, `encoding` et `with_bom` de [`/search/csv`](#post-searchcsv), les filtres comme noms de colonnes, et, propres à addok-rs, `nearest` et `radius` comme [`/reverse/batch`](#post-reversebatch).

**La réponse** est le fichier, suivi de 15 colonnes : `result_latitude`, `result_longitude`, `result_label`, `result_distance` (en mètres entiers), `result_type`, `result_id`, `result_housenumber`, puis `result_name`, `result_postcode`, `result_city`, `result_context`, `result_citycode`, `result_oldcitycode`, `result_oldcity` et `result_district`. Comme pour `/search/csv`, la colonne `result_street`, toujours vide chez addok-csv, n'est pas écrite.

- **Une ligne dont la position n'est pas faite de nombres** reste sans résultat, comme dans addok-csv.
- **Une latitude hors de [-90, 90)** fait refuser le fichier avec une erreur 400 qui nomme sa ligne, là où addok-csv échoue sur toute la requête.
- **Les filtres fonctionnent,** chaque ligne filtrée par la valeur de ses colonnes, alors qu'addok-csv 1.1.0 échoue dessus.

### `GET /search`

`GET /search` est le point d'entrée JSON d'addok : une adresse par requête, ses résultats au format GeoJSON. Il donne les réponses d'addok 1.3.2, scores compris, dans le même JSON, à l'ordre des clés près.

```sh
# Une adresse complète
curl 'http://localhost:7878/search?q=8+rue+de+la+paix+paris&autocomplete=0&limit=1'

# Une adresse en cours de saisie : le dernier mot est complété
curl 'http://localhost:7878/search?q=8+rue+de+la+paix+par'
```

| Paramètre | Rôle | Par défaut |
|---|---|---|
| `q` | L'adresse cherchée (obligatoire) | — |
| `autocomplete` | `1` : le dernier mot est pris pour le début d'un mot, comme pendant une saisie ; `0` (`false`, `no` et `off` valent aussi) pour une adresse complète. Une valeur vide vaut `1`, comme chez addok | `1` |
| `limit` | Le nombre maximal de résultats, de 1 à 100 | `5` |
| `type`, `citycode`, `postcode` | La valeur d'un [filtre](#filtrer-les-résultats) ; plusieurs valeurs séparées par des espaces, ou en répétant le paramètre | aucun filtre |
| `lat`, `lon` | Le [point autour duquel chercher](#chercher-autour-dun-point), en degrés ; `latitude`, et `lng`, `long` ou `longitude`, valent aussi | aucun point |

**La réponse** est une `FeatureCollection` GeoJSON, en `application/json; charset=utf-8` :

```json
{
  "attribution": "BAN",
  "features": [
    {
      "geometry": {"coordinates": [2.330992, 48.868831], "type": "Point"},
      "properties": {
        "banId": "36188683-f31c-4bce-85ad-17a842494e3e",
        "city": "Paris",
        "citycode": "75102",
        "context": "75, Paris, Île-de-France",
        "district": "Paris 2e Arrondissement",
        "housenumber": "8",
        "id": "75102_6998_00008",
        "importance": 0.60466,
        "label": "8 Rue de la Paix 75002 Paris",
        "name": "8 Rue de la Paix",
        "postcode": "75002",
        "score": 0.9640599999999998,
        "street": "Rue de la Paix",
        "type": "housenumber",
        "x": 650924.49,
        "y": 6863408.22
      },
      "type": "Feature"
    }
  ],
  "licence": "ETALAB-2.0",
  "limit": 1,
  "query": "8 rue de la paix paris",
  "type": "FeatureCollection",
  "version": "draft"
}
```

- **Chaque résultat est un `Feature` :** sa position en longitude et latitude, puis ses propriétés : le libellé (`label`), le score non arrondi (`score`), et les champs du document de la BAN, coordonnées Lambert 93 (`x`, `y`) comprises. Un champ vide ou nul est omis, comme chez addok.
- **Un numéro trouvé** ajoute `housenumber` et `street`, et son `name` commence par le numéro. Son `id` et sa position sont ceux du numéro.
- **Avec un point,** chaque résultat a sa `distance` au point, en mètres entiers.
- **La réponse rappelle la requête :** `query`, `limit`, `filters` quand des filtres sont passés, et `center`, longitude puis latitude, quand un point l'est, sauf une coordonnée nulle, comme chez addok.
- **Les erreurs sont celles d'addok :** 400 sans `q`, avec un `limit` qui n'est pas un entier de 1 à 100 (`0` vaut `5`, comme chez addok), ou une coordonnée qui n'est pas un nombre ou sort de son domaine ; 413 pour une requête de plus de 200 caractères.
- **Pour une adresse complète, passez `autocomplete=0`.** C'est l'appel que fait `/search/csv`, avec ses scores. Laissée active, comme par défaut chez addok, l'autocomplétion cherche aussi les mots que le dernier commence, et note autrement les libellés : 1 pour un libellé égal à la requête, 0,9 pour un libellé qui commence par elle, 0,7 pour un libellé qui la contient.

### `GET /reverse`

`GET /reverse` est le géocodage inverse d'addok : les adresses les plus proches d'une position, au format GeoJSON de [`/search`](#get-search).

```sh
curl 'http://localhost:7878/reverse?lat=48.8686&lon=2.3317'
curl 'http://localhost:7878/reverse?lat=48.8686&lon=2.3317&limit=3&type=housenumber'
```

| Paramètre | Rôle | Par défaut |
|---|---|---|
| `lat`, `lon` | La position, en degrés (obligatoires) ; `latitude`, et `lng`, `long` ou `longitude`, valent aussi | — |
| `limit` | Le nombre de résultats, sans plafond, comme chez addok ; de 1 à 100 avec `nearest` | `1` |
| `type`, `citycode`, `postcode` | La valeur d'un [filtre](#filtrer-les-résultats) | aucun filtre |
| `nearest` | `1` pour l'[adresse la plus proche](#ladresse-la-plus-proche--nearest) dans le rayon (propre à addok-rs) | désactivé |
| `radius` | Le rayon de `nearest`, en mètres, jusqu'à 10 000 | `5000` |

- **Comme chez addok,** les candidats sont les adresses des environs immédiats de la position (au moins une centaine de mètres alentour), et d'un cran plus loin (au moins 200 m) s'il n'y en a aucune : au-delà, la réponse est vide. Chaque rue est représentée par celui de ses numéros le plus proche, ou par son propre point s'il est plus proche.
- **Le score ne dépend que de la distance,** et chaque résultat a sa `distance` en mètres entiers.
- **Les erreurs sont celles d'addok :** 400 sans `lon`, puis sans `lat`, avec une coordonnée qui n'est pas un nombre ou sort de son domaine, ou un `limit` qui n'est pas un entier.

### `GET /health`

```sh
curl http://localhost:7878/health
```

```json
{"cores":8,"documents":2464369,"status":"HEALTHY","version":"0.17.0"}
```

- **La réponse est immédiate :** pas de géocodage, et pas d'attente derrière les requêtes en cours, même quand tous les cœurs sont occupés. C'est le point à interroger au démarrage, jusqu'à ce qu'il réponde, puis pour la supervision.
- **`documents`** est le nombre de documents de l'index chargé, de quoi vérifier que c'est le bon (2 464 369 pour l'export national du 2026-10-02).
- **`cores`** est le nombre de cœurs sur lesquels le serveur géocode, `--cores` ou limite du conteneur comprise.
- **`status`** vaut `HEALTHY`, comme le `/health` d'addok.
- **`version`** est celle d'`addok-cli`, que `addok-cli --version` donne aussi sans serveur.

### L'en-tête `X-Addok-Warning`

Quand une requête laisse des lignes sans résultat pour une autre raison qu'une adresse introuvable, la réponse le dit dans un en-tête, et le serveur l'écrit dans son journal :

```
X-Addok-Warning: query_too_long; limit=200; count=1; rows=352
```

- **`limit`** est la longueur maximale d'une requête, 200 caractères comme dans addok. La plus longue adresse réelle mesurée sur 9,5 millions de requêtes en fait 162.
- **`count`** est le nombre de lignes concernées, et **`rows`** leurs numéros, comptés à partir de 1 (les 100 premiers).
- **`addok-cli batch`** écrit le même avertissement sur la sortie d'erreur.

---

## 7. Exemples de clients

### curl

```sh
# Parquet vers Parquet, avec /batch
curl -F data=@adresses.parquet \
     -F columns=adresse -F columns=ville -F columns=code_postal \
     http://localhost:7878/batch -o geocodees.parquet

# CSV (séparé par des points-virgules) vers Parquet
curl -F data=@adresses.csv \
     -F columns=adresse -F columns=ville -F columns=code_postal \
     -F output_format=parquet \
     http://localhost:7878/batch -o geocodees.parquet

# CSV vers CSV, avec l'interface d'addok
curl -F data=@adresses.csv \
     -F columns=adresse -F columns=ville -F columns=code_postal \
     http://localhost:7878/search/csv -o geocodees.csv
```

> 💡 curl donne un sens spécial au `;` dans les valeurs de `-F`. Pour passer un point-virgule comme séparateur, utilisez `--form-string "input_delimiter=;"`.

### Python : un petit fichier

```python
import io

import polars as pl
import requests

adresses = pl.read_parquet("adresses.parquet")
tampon = io.BytesIO()
adresses.write_parquet(tampon)

reponse = requests.post(
    "http://localhost:7878/batch",
    files={"data": ("adresses.parquet", tampon.getvalue())},
    data={"columns": ["adresse", "ville", "code_postal"]},
    timeout=300,
)
reponse.raise_for_status()
geocodees = pl.read_parquet(io.BytesIO(reponse.content))
```

### Python : un gros fichier, à pleine vitesse

Une requête n'occupe qu'un cœur du serveur. Pour un gros fichier, découpez-le en **morceaux d'environ 1 000 lignes consécutives**, et gardez **au moins autant de requêtes en vol que le serveur a de cœurs** :

```python
import io
from concurrent.futures import ThreadPoolExecutor

import polars as pl
import requests

URL = "http://localhost:7878/batch"
COLONNES = ["adresse", "ville", "code_postal"]
LIGNES_PAR_REQUETE = 1_000
REQUETES_EN_VOL = 32  # au moins le nombre de cœurs du serveur


def geocoder(morceau: pl.DataFrame) -> pl.DataFrame:
    tampon = io.BytesIO()
    morceau.write_parquet(tampon)
    reponse = requests.post(
        URL,
        files={"data": ("morceau.parquet", tampon.getvalue())},
        data={"columns": COLONNES},
        timeout=300,
    )
    reponse.raise_for_status()
    return pl.read_parquet(io.BytesIO(reponse.content))


adresses = pl.read_parquet("adresses.parquet")
morceaux = [adresses.slice(debut, LIGNES_PAR_REQUETE)
            for debut in range(0, adresses.height, LIGNES_PAR_REQUETE)]
with ThreadPoolExecutor(REQUETES_EN_VOL) as pool:
    geocodees = pl.concat(list(pool.map(geocoder, morceaux)))  # map garde l'ordre
geocodees.write_parquet("geocodees.parquet")
```

Ainsi réglé, un client sur la même machine que le serveur dépasse 40 000 lignes/s sur 8 cœurs.

---

## 8. Lire les résultats

### Les colonnes de résultat

| Colonne | Contenu | Type Parquet |
|---|---|---|
| `latitude`, `longitude` | Position du résultat : celle du numéro quand un numéro a été trouvé, sinon celle de la rue, du lieu-dit ou de la commune | Float64 |
| `result_label` | Libellé complet, par exemple `131 Montée de Caluire 01400 Châtillon-sur-Chalaronne` | texte |
| `result_score` | Score du meilleur résultat, entre 0 et 1, arrondi à deux décimales | Float64 |
| `result_score_next` | Score du deuxième résultat, arrondi ; `0` s'il n'y en a pas | Float64 |
| `result_type` | `housenumber` (numéro), `street` (rue), `locality` (lieu-dit) ou `municipality` (commune) | texte |
| `result_id` | Identifiant BAN (clé d'interopérabilité) du numéro ou de la voie, par exemple `01093_0041_00131` ; code INSEE pour une commune | texte |
| `result_housenumber` | Numéro trouvé, tel que la BAN l'écrit (`131`, `4bis`…) ; vide sinon | texte |
| `result_name` | Nom de la voie, du lieu-dit ou de la commune, sans le numéro | texte |
| `result_postcode` | Code postal | texte |
| `result_city` | Commune | texte |
| `result_context` | Département, son nom et sa région, par exemple `01, Ain, Auvergne-Rhône-Alpes` | texte |
| `result_citycode` | Code INSEE de la commune | texte |
| `result_oldcitycode`, `result_oldcity` | Code INSEE et nom de l'ancienne commune, pour les communes fusionnées : celle de la voie, ou celle du numéro avec un index construit avec [`--numbers`](#lancienne-commune-propre-à-chaque-numéro----numbers) | texte |
| `result_district` | Arrondissement municipal (Paris, Lyon, Marseille) | texte |

En CSV, toutes ces valeurs sont du texte et une valeur absente est une cellule vide. En Parquet, une valeur absente est `null`.

### Le numéro découpé : numéro, complément, forme courte

`result_housenumber` donne le numéro tel que la BAN l'écrit, numéro et complément collés (`12bis`, `7C`). Sur demande, addok-rs le rend aussi découpé, en trois colonnes :

| Colonne | Contenu | `12bis` | `7C` | `11bis a` |
|---|---|---|---|---|
| `result_num` | Le numéro, ses seuls chiffres | `12` | `7` | `11` |
| `result_num_complement` | Le complément, tel que la BAN l'écrit (la référence) | `bis` | `C` | `bis a` |
| `result_num_complement_short` | Le complément en forme courte, en minuscules, pour rapprocher d'autres données : `bis` → `b`, `ter` → `t`, `quater` → `q`, `quinquies` → `c`, `sexies` → `s`, une lettre seule reste. Un complément d'une autre forme reste tel quel | `b` | `c` | `bis a` |

- **Pour les obtenir,** nommez les colonnes voulues dans `result_columns` (`-F result_columns=result_num -F result_columns=result_num_complement`), ou passez `--result-columns result_num,result_num_complement` à `addok-cli batch`. Sans cela, la réponse ne change pas. addok ignore ces noms : on peut les envoyer aux deux moteurs.
- **Elles sont vides** sans numéro, et les deux colonnes de complément sont vides sans complément.
- **La forme courte n'est jamais vide quand un complément existe :** une jointure sur cette colonne ne perd pas les compléments rares (`bis a`, `appt 1`), qui gardent leur forme.

### Le score et le seuil

- **Le score mesure la ressemblance** entre la requête et le libellé trouvé, pour l'essentiel, pondérée par l'importance de la voie ou de la commune. C'est l'échelle de scores d'addok, inchangée.
- **Une ligne n'a de résultat que si son meilleur score, arrondi à deux décimales, dépasse strictement `min_score`** (0,5 par défaut). Sinon, toutes ses colonnes de résultat restent vides (`null` en Parquet).
- **Les scores écrits sont arrondis à deux décimales,** comme chez addok-csv, sauf [sur demande](#scores-non-arrondis-et-nombre-de-résultats--round_scores-limit).
- **Un écart faible entre `result_score` et `result_score_next`** signale une ambiguïté : deux adresses ressemblent presque autant à la requête.
- **Le seuil de confiance au-delà duquel accepter un résultat** dépend de l'usage, et se calibre sur un échantillon vérifié de ses propres données. Un seuil réglé sur l'image `etalab/addok` est à recalibrer (voir [Passer d'addok à addok-rs](#11-passer-daddok-à-addok-rs)).

### Compléter les adresses incomplètes

Il n'y a rien de particulier à faire. Si le code postal ou la ville manque dans une ligne, laissez la cellule vide : la recherche s'appuie sur le reste de l'adresse. Le résultat apporte alors le code postal (`result_postcode`), la commune (`result_city`), le code INSEE (`result_citycode`) et le contexte (`result_context`) de l'adresse trouvée. Ce cas est vérifié face à addok, avec 99,90 % de réponses identiques sans code postal et 99,92 % sans ville.

### Filtrer les résultats

Les filtres d'addok ne gardent que les adresses d'un type, d'une commune ou d'un code postal :

| Filtre | Garde les résultats… |
|---|---|
| `type` | de ce type : `housenumber`, `street`, `locality` ou `municipality` |
| `citycode` | de cette commune (code INSEE) |
| `postcode` | de ce code postal |

Sur un fichier, un filtre ne prend pas une valeur mais **le nom d'une colonne** : chaque ligne est filtrée par sa propre valeur, comme dans addok-csv.

```sh
# Chaque adresse cherchée dans le code postal de sa colonne code_postal
curl -F data=@adresses.csv -F columns=adresse -F columns=ville \
     -F postcode=code_postal http://localhost:7878/search/csv -o geocodees.csv

# La même chose sans serveur, en ne gardant que les numéros
addok-cli batch ban.addok adresses.parquet geocodees.parquet \
     --columns adresse,ville --filters postcode=code_postal,type=type_voulu
```

- **Plusieurs filtres :** une adresse doit les satisfaire tous. **Plusieurs colonnes pour un même filtre** (`-F postcode=cp1 -F postcode=cp2`) : l'une ou l'autre de leurs valeurs suffit.
- **Une cellule vide ne filtre rien** pour sa ligne.
- **Une colonne absente du fichier est refusée,** comme une colonne de requête absente.
- **`type` décide du numéro.** Avec `housenumber` pour seule valeur, une ligne n'a de résultat que si son numéro est trouvé. Avec `street`, `locality` ou `municipality` seuls, le numéro de la requête est ignoré. Sans `type`, ou avec `housenumber` parmi d'autres valeurs, le numéro est cherché comme d'habitude.
- **Un filtre est une contrainte stricte.** Il réduit ce que la recherche peut trouver : sous filtre, addok ne tente pas non plus de corriger les fautes de frappe d'une adresse dont d'autres mots sont trouvés. addok-rs fait de même. Le [repli sur la commune](#code-postal-faux--le-repli-sur-la-commune) garde lui aussi les filtres : avec un filtre `postcode`, il ne peut pas sortir de ce code postal.

### Chercher autour d'un point

Un point, `lat` et `lon` en degrés, favorise les adresses proches, comme dans addok : pour un nom de rue que portent cent communes, celle du point passe devant.

```sh
curl 'http://localhost:7878/search?q=rue+de+la+paix&lat=45.76&lon=4.83&limit=3'
```

- **La distance compte dans le score,** jusqu'à 0,1 au point même, et plus du tout au-delà de 100 km. La recherche ajoute aussi les adresses des environs immédiats du point (au moins une centaine de mètres alentour), même quand les mots de la requête ne suffisent pas à les trouver : un numéro seul (`12`) trouve ainsi les numéros 12 les plus proches.
- **Les scores changent d'échelle.** Avec un point, le score est divisé par 1,2 au lieu de 1,1. Une adresse à plus de 100 km du point a donc un score plus bas qu'elle n'aurait sans point. Un seuil de confiance réglé sans point n'est pas valable avec : mesurez-le sur vos propres données.
- **Une coordonnée nulle ne compte pas pour les environs,** comme chez addok, qui la prend pour une absence ; la distance, elle, est toujours comptée.
- **Sur un fichier,** `lat` et `lon` nomment deux colonnes, comme dans addok-csv : chaque ligne est cherchée autour de son propre point, et une ligne dont une des deux cellules est vide est cherchée sans point. Le [repli sur la commune](#code-postal-faux--le-repli-sur-la-commune) garde le point.
- **Les erreurs d'un fichier sont refusées clairement** (erreur 400 qui nomme la ligne), là où addok-csv ignore les deux premières et échoue sur toute la requête pour la troisième : une seule des deux colonnes nommée, une colonne absente du fichier, une valeur qui n'est pas un nombre ou une latitude hors de [-90, 90).

### L'adresse la plus proche : `nearest`

Le géocodage inverse d'addok ne cherche qu'aux alentours immédiats de la position, à une centaine de mètres au moins, puis un cran plus loin, à 200 m au moins. Au-delà, il ne répond rien, même s'il y a une adresse à 400 m ; et quand l'adresse la plus proche se trouve juste hors de ces alentours, il en rend une plus lointaine. `nearest=1` (`--nearest on` en ligne de commande) cherche l'adresse **la plus proche dans un rayon donné**, 5 km par défaut :

| Position | addok répond | dont pas l'adresse la plus proche | `nearest` répond |
|---|---|---|---|
| Sur une adresse, ou à 30 m ou 100 m | 100 % | 0 % | 100 %, les mêmes réponses |
| À 300 m d'une adresse | 98,5 % | 3,6 % (35 m plus loin en moyenne) | 100 % |
| À 1 km d'une adresse | 78,2 % | 4,2 % (43 m plus loin) | 100 % |
| Au hasard en France métropolitaine (cadre englobant, mer comprise) | 32,2 % | 4,9 % (47 m plus loin) | 58,7 % |

- **Là où addok trouve l'adresse la plus proche, `nearest` rend la même réponse.** Il n'en change que là où addok se trompe ou ne répond rien. Sur 300 positions, ses réponses ont été vérifiées contre toutes les 28,5 millions de positions de la BAN.
- **Le coût vient du vide.** Près d'une adresse, `nearest` répond aussi vite que la recherche d'addok ; loin de toute adresse, il explore tout le rayon : environ 0,5 ms par position sans adresse à moins de 5 km, 2 ms pour 10 km.

### Code postal faux : le repli sur la commune

Sur demande, un code postal faux ne fait plus perdre l'adresse. C'est le cas en particulier dans les villes à plusieurs codes postaux, quand le code saisi est celui de la ville mais d'un autre quartier. Avec le [numéro sans complément](#numéro-sans-complément--plain_number), c'est l'une des deux différences de recherche voulues avec addok. Par exemple :

> `4 RUE CLEMENT MAROT, PERPIGNAN, 66100` rend `4 Rue Clément Marot 66000 Perpignan`.

- **Pour l'activer :** il est désactivé par défaut, et addok-rs répond alors comme addok.
  - Avec `/search/csv` ou `/batch`, ajoutez le champ `postcode_fallback=1` : `curl … -F postcode_fallback=1 …`. addok ignore ce champ, on peut donc l'envoyer aux deux moteurs.
  - Avec `addok-cli batch`, passez `--postcode-fallback on`.
  - Il coûte du débit : environ 35 000 lignes/s au lieu de 41 000, mesuré sur 648 328 adresses réelles.
- **Quand le repli s'applique :** le meilleur résultat d'une ligne n'est pas un numéro de score au moins 0,62, et la requête contient un code postal (un mot de cinq chiffres).
- **Quand il ne s'applique pas :** la première réponse est une voie, un lieu-dit ou une commune, située dans une commune que la requête nomme et qui n'a qu'un code postal. Le code postal est alors juste, et c'est le numéro qui manque à la BAN. Paris, Marseille et Lyon comptent pour toute la ville, tous arrondissements confondus.
- **Ce qu'il fait :** la ligne est cherchée une seconde fois, sans le code postal.
- **Quand la seconde réponse est gardée :** seulement si c'est un numéro de score au moins 0,62, dans une commune que la requête nomme (son nom actuel ou celui d'une commune fusionnée).
- **Sinon,** la première réponse reste.
- **Le score rendu** est alors celui de la requête sans code postal.
- **Ce qui ne change pas :** une réponse déjà sûre n'est jamais cherchée deux fois, et son score reste celui d'addok.

### Numéro sans complément : `plain_number`

Sur demande, un numéro dont la BAN n'a pas le complément rend le numéro simple de la même voie, plutôt que la voie seule. Par exemple :

> `12 BIS RUE DE LA PAIX, PARIS`, quand la BAN a le 12 mais pas le 12 bis, rend `12 Rue de la Paix 75002 Paris` au lieu de `Rue de la Paix 75002 Paris`.

- **Pour l'activer :** il est désactivé par défaut, et addok-rs répond alors comme addok.
  - Avec `/search/csv` ou `/batch`, ajoutez le champ `plain_number=1` : `curl … -F plain_number=1 …`. addok ignore ce champ, on peut donc l'envoyer aux deux moteurs.
  - Avec `addok-cli batch`, passez `--plain-number on`.
  - Il coûte environ 5 % de débit : 48 000 lignes/s au lieu de 50 700, mesuré sur 7,68 millions d'adresses réelles.
- **Quand il s'applique :** le meilleur résultat d'une ligne est une voie de score au moins 0,62, le numéro de la requête porte un complément (`12 BIS`, `4B`), et la voie a ce numéro sans complément. Avec le repli sur la commune, il s'applique après lui.
- **Quand il ne s'applique pas :** sous 0,62, la voie trouvée est le plus souvent une autre que celle saisie. Elle reste une voie plutôt que de recevoir un numéro.
- **Ce qu'il rend :** le numéro simple, avec `result_type` à `housenumber`, sa position et son identifiant. Dans la BAN, le numéro simple est à une vingtaine de mètres du numéro avec complément (médiane), là où le point de la voie en est à 90 m.
- **Le numéro rendu n'est pas celui saisi :** `result_housenumber` vaut `12` pour `12 BIS`. Pour repérer ces lignes, comparez-le au numéro de la ligne.
- **Ce qui ne change pas :** le score reste celui de la voie, si bien qu'aucune ligne ne passe un seuil grâce à lui. Le classement ne change pas non plus.
- **Ce qu'il apporte :** sur 7,68 millions d'adresses réelles, 40 131 réponses qui n'avaient que la voie reçoivent un numéro, dont au moins 89 % sur la voie, au numéro et au code postal saisis.

### Scores non arrondis et nombre de résultats : `round_scores`, `limit`

Sur demande, `/search/csv`, `/batch` et `addok-cli batch` rendent le meilleur résultat et les scores exactement comme `/search` avec `autocomplete=0`. C'est utile à un client qui compare le score à ses propres seuils, ou qui vient d'un autre serveur CSV qu'addok-csv : addok-server, par exemple, cherche 2 résultats par ligne et écrit les scores sans les arrondir.

- **`round_scores=0`** écrit `result_score` et `result_score_next` tels que la recherche les donne (`0.7451234…`), au lieu de les arrondir à deux décimales. Arrondi, un score passe un seuil qu'il n'atteint pas : 0,746 devient 0,75.
- **`limit=N`**, de 1 à 100, fixe le nombre de résultats cherchés pour chaque ligne : 3 par défaut, comme addok-csv. Le meilleur résultat peut en dépendre, comme dans addok, qui rassemble ses candidats d'après ce nombre. Avec `limit=1`, il n'y a pas de résultat suivant, et `result_score_next` vaut `0`.
- **Pour les activer :** avec `/search/csv` ou `/batch`, ajoutez les champs `limit=2` et `round_scores=0` (`false`, `off` et `no` valent aussi). Avec `addok-cli batch`, passez `--limit 2 --round-scores off`. addok-csv ignore ces champs : on peut les envoyer aux deux moteurs.
- **Ce qui ne change pas :** `min_score`, le repli sur la commune et le numéro sans complément décident toujours sur le score arrondi. Sans ces champs, la réponse reste celle d'addok-csv, à l'octet près.
- **Ce que ça change,** sur un échantillon de 500 794 adresses réelles où les scores sous 0,90 sont surreprésentés :
  - l'arrondi fait passer 1,19 % des lignes de l'autre côté d'un seuil à 0,60 ou à 0,75, toujours vers le haut ;
  - passer de 3 à 2 résultats change le meilleur résultat de 0,15 % des lignes.
- **Vérifié :** avec `limit=2`, `round_scores=0` et `min_score=0`, chacune des 500 794 lignes rend le même résultat, le même score et le même score suivant que `/search?limit=2&autocomplete=0`.

---

## 9. Mettre à jour la BAN

La BAN publie un nouvel export chaque nuit. Pour en profiter :

1. **Téléchargez** le nouvel `adresses-addok-france.ndjson.gz` ([section 3](#télécharger-lexport)), et le nouvel `adresses-france.csv.gz` si vous construisez avec [`--numbers`](#lancienne-commune-propre-à-chaque-numéro----numbers).
2. **Reconstruisez l'index au même endroit :**
   ```sh
   addok-cli build adresses-addok-france.ndjson.gz ban.addok
   ```
   Le remplacement est atomique. Un serveur en cours d'exécution continue de répondre avec l'ancien index pendant toute la construction, et même après.
3. **Redémarrez le serveur** pour qu'il serve le nouvel index. Le redémarrage est quasi instantané, l'index n'ayant pas à être chargé.

Avec Docker, la construction se fait dans un conteneur à part, sur le même dossier, que le serveur monte en lecture seule :

```sh
cd /chemin/vers/le/dossier
curl -LO https://adresse.data.gouv.fr/data/ban/adresses/latest/addok/adresses-addok-france.ndjson.gz
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/data" --entrypoint addok-cli \
  ghcr.io/wildbenji/addok-rs build /data/adresses-addok-france.ndjson.gz /data/ban.addok
docker restart addok-rs
curl http://localhost:7878/health   # « documents » donne le nombre du nouvel index
```

Avec `addok-cli batch`, il n'y a rien à redémarrer : chaque lancement ouvre l'index tel qu'il est.

**Si l'index est construit sur une autre machine,** copiez-le dans le même dossier sous un autre nom, puis renommez-le (`mv`) sur l'ancien. Écraser directement le fichier qu'un serveur a ouvert (`cp`, `scp` ou `rsync --inplace`) le ferait tomber, ou lui ferait lire un mélange des deux index.

---

## 10. Mettre en production

### Dimensionner

- **Les cœurs font le débit.** Comptez environ 9 700 adresses/s sur un seul cœur, et de l'ordre de 7 500 par cœur quand tous travaillent (45 300 sur les 6 cœurs performance d'un M1 Pro), avec des adresses en ordre naturel.
- **La mémoire doit garder l'index en cache :** environ 2 Go en plus du reste. Si l'index ne tient pas en cache, chaque recherche attend le disque et le débit s'effondre.

### Sécuriser

> ⚠️ Comme addok, le serveur fait confiance à ses clients : il n'impose ni authentification ni limite de taille aux fichiers envoyés.

- **Gardez-le sur un réseau interne.**
- **S'il doit être exposé au-delà,** placez devant lui un frontal (nginx, Traefik, une passerelle d'API) qui authentifie les clients, limite la taille des requêtes et leur débit, et termine le TLS.

### Superviser

- **Disponibilité :** `GET /health` répond même sous pleine charge. Vérifiez `status` et que `documents` correspond à l'index attendu.
- **Avertissements :** le serveur écrit dans son journal chaque requête qui laisse des lignes sans résultat (voir [`X-Addok-Warning`](#len-tête-x-addok-warning)).

### Tirer le meilleur des performances

- **En local, préférez `addok-cli batch`.** Il n'y a ni réseau ni découpage à gérer, et il utilise tous les cœurs : environ 45 000 lignes/s sur un M1 Pro à 8 cœurs, lecture et écriture comprises.
- **En HTTP, envoyez plusieurs requêtes à la fois.** Chaque requête n'occupe qu'un cœur. Envoyez des morceaux d'environ 1 000 lignes, avec au moins autant de requêtes en vol que de cœurs côté serveur ; quatre fois plus ne nuit pas. Ainsi réglé, `/search/csv` dépasse 40 000 lignes/s.
- **Gardez les lignes dans leur ordre naturel.** Des adresses voisines (même département, même commune) partagent les mêmes données d'index, qui restent alors en cache. Géocoder des lignes triées par département est nettement plus rapide que géocoder les mêmes lignes mélangées : envoyez donc des morceaux de lignes **consécutives**, pas des lignes tirées au hasard.
- **Partagez la machine avec `--cores`** quand d'autres traitements tournent à côté.

---

## 11. Passer d'addok à addok-rs

addok-rs est fait pour remplacer un addok qui géocode par lots avec `/search/csv`, ou une adresse à la fois avec `/search`, `/reverse` et `/reverse/csv`, sans toucher au client.

1. **Construisez l'index** à partir de l'export NDJSON de la BAN ([section 3](#3-construire-lindex)). L'archive `addok.db` et `dump.rdb` d'addok ne sert pas.
2. **Lancez le serveur** sur le port 7878, comme addok ([section 5](#5-faire-tourner-le-serveur--addok-cli-serve)).
3. **Pointez le client vers addok-rs.** `/search/csv` accepte les mêmes paramètres et rend les mêmes colonnes, dans le même ordre et au même format. Seule `result_street`, toujours vide chez addok-csv, disparaît. `/search` et `/reverse` rendent le même JSON qu'addok, autocomplétion comprise, et `/reverse/csv` les mêmes colonnes. Un client d'addok-server plutôt que d'addok-csv ajoute les champs `limit=2` et `round_scores=0` pour retrouver ses résultats et ses scores ([détails](#scores-non-arrondis-et-nombre-de-résultats--round_scores-limit)) ; certaines de ses colonnes restent différentes, entre autres `result_name`, `result_street` et `result_status`.
4. **Recalibrez votre seuil de confiance.** addok-rs suit addok 1.3.2. Si vous veniez de l'image `etalab/addok` (addok 1.0.3, de 2022), les scores bougent  : trois ans de corrections amont séparent les deux (66 types de voie reconnus au lieu d'environ 38, libellés des communes fusionnées, règles phonétiques réécrites). Mesurez le seuil sur un échantillon vérifié de vos propres données.
5. **Vérifiez les paramètres.** `lat` et `lon` fonctionnent, mais une colonne absente ou une valeur illisible est refusée avec une erreur 400, là où addok-csv l'ignore ou échoue. Les filtres (`type`, `citycode`, `postcode`), eux, fonctionnent, alors qu'addok-csv 1.1.0 échouait dessus.
6. **Retirez les contournements devenus inutiles :** le champ `delimiter` envoyé pour éviter un séparateur mal deviné, et le nettoyage des lignes trop longues fait pour ne pas perdre tout un fichier.
7. **Une fois la bascule faite,** Redis et SQLite peuvent être arrêtés.

Ensuite, deux pas facultatifs :

- **Passer à `/batch`** pour échanger du Parquet typé plutôt que du CSV ([section 6](#post-batch)).
- **Activer les améliorations** : le [repli sur la commune](#code-postal-faux--le-repli-sur-la-commune), le [numéro sans complément](#numéro-sans-complément--plain_number), le [numéro découpé](#le-numéro-découpé--numéro-complément-forme-courte) et l'[adresse la plus proche](#ladresse-la-plus-proche--nearest). addok ignore les champs `postcode_fallback`, `plain_number`, `result_columns`, `nearest` et `radius`, ce qui permet de les envoyer aux deux moteurs pendant la transition. L'[ancienne commune propre à chaque numéro](#lancienne-commune-propre-à-chaque-numéro----numbers), elle, se choisit à la construction de l'index.

---

## 12. Dépannage

| Message | Cause | Que faire |
|---|---|---|
| `--cores 9: this machine has 8 cores available` | Plus de cœurs demandés que la machine (ou le conteneur) n'en offre | Choisir un nombre entre 1 et celui indiqué |
| `--cores takes a whole number from 1 to 8, not "0"` | Valeur non entière, nulle ou négative | Donner un entier positif |
| `index format version 1; this build reads version 2; rebuild it with addok-cli build` | Index construit par une autre version d'addok-rs | Relancer `addok-cli build` |
| `index without a GeohashCells section: written by an older addok-rs, or damaged; rebuild it with addok-cli build` | Index construit par une version plus ancienne d'addok-rs (avant la 0.11, ou avant une autre section ajoutée depuis), ou fichier abîmé | Relancer `addok-cli build` |
| `not an addok-rs index` | Le fichier n'est pas un index addok-rs | Vérifier le chemin passé à `serve` ou `batch` |
| `adresses-addok-france.ndjson.gz, line 3: …` | Ligne illisible dans l'export de la BAN, souvent un téléchargement interrompu | Télécharger l'export à nouveau ; l'ancien index est intact |
| `…: name its format with --input-format or --output-format` | Extension de fichier non reconnue | Préciser `--input-format` ou `--output-format` |
| `no column "adresse"` | Une colonne de `--columns` (ou du champ `columns`) n'existe pas dans le fichier | Vérifier les noms et la casse ; pour un CSV, vérifier aussi le séparateur |
| `the CSV is not UTF-8` | CSV d'entrée dans un autre encodage (Windows-1252, par exemple) | Le convertir en UTF-8 |
| `4 cells under a header of 3, row 12` | Une ligne du CSV a plus de cellules que l'en-tête : souvent un séparateur dans une adresse sans guillemets | Mettre la valeur entre guillemets, ou choisir un autre séparateur |
| 400 `Cannot found column 'adresse' in columns ['adresse,ville,code_postal']` | `/search/csv` : une colonne demandée n'existe pas dans le fichier, quel que soit le séparateur usuel essayé | Vérifier les noms de colonnes ; pour un séparateur inhabituel, l'indiquer avec le champ `delimiter` |
| 400 `Cannot found column 'cp' in columns [...]`, ou `no column "cp"` | Un filtre nomme une colonne que le fichier n'a pas | Vérifier le nom de la colonne donnée au filtre |
| 400 `invalid number "abc" in column "lat", row 12` | La colonne d'un point contient autre chose qu'un nombre à cette ligne | Corriger la cellule, ou la vider pour chercher la ligne sans point |
| 400 `"lat" names a column without "lon"` | Une seule des deux colonnes du point est nommée | Nommer les deux, ou aucune |
| 400 `latitude … out of range …, row 12` | Une latitude d'un fichier (`/reverse/csv`, `/reverse/batch`, `addok-cli reverse`, ou une colonne `lat` de `/search/csv` et `/batch`) est hors de [-90, 90) | Corriger la cellule, ou la vider |
| `no position columns: name them with lat and lon` | Le fichier n'a aucune des colonnes que lit addok-csv (`latitude` ou `lat`, `longitude`, `lon`, `lng` ou `long`) | Nommer les colonnes avec `lat` et `lon` (`--lat`, `--lon`) |
| 400 `"radius" goes with "nearest"`, ou `invalid "radius": …` | `radius` sans `nearest`, ou hors de ]0, 10 000] mètres | Passer `nearest=1`, et un rayon valable |
| En-tête `X-Addok-Warning: query_too_long; …; rows=12`, ou `warning: 1 row longer than 200 characters left without a result: row 12` | Une ligne dépasse 200 caractères : elle reste sans résultat, les autres sont géocodées | Nettoyer la ligne indiquée, souvent du texte parasite (lorem ipsum, données de test) |
| `/data/ban.addok: No such file or directory`, le conteneur s'arrête aussitôt | Pas d'index à la racine du dossier monté sur `/data`, ou sous un autre nom | Vérifier le chemin du volume et le nom du fichier ([Avec Docker](#avec-docker)) |
| `Permission denied` en construisant l'index avec Docker | Le dossier monté n'est pas accessible en écriture à l'utilisateur du conteneur | Ajouter `--user "$(id -u):$(id -g)"` |
| Débit bien plus faible qu'attendu | Requêtes envoyées une par une, lignes mélangées, ou index qui ne tient pas en cache | Voir [Tirer le meilleur des performances](#tirer-le-meilleur-des-performances) |

---

## 13. Limites actuelles

Toutes les fonctions d'addok qui servent à géocoder sont portées : recherche, autocomplétion, filtres, recherche autour d'un point et géocodage inverse.

addok-rs ne géocode que les adresses françaises de la BAN : son pipeline est celui qu'addok utilise pour la France, écrit en dur.
