# addok-rs

**Le géocodage des adresses françaises d'[addok](https://github.com/addok/addok), réécrit en Rust : les mêmes réponses, environ quarante fois plus vite, sans Redis ni SQLite.**

[![Licence MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](LICENSE)
[![Image Docker](https://img.shields.io/badge/docker-ghcr.io%2Fwildbenji%2Faddok--rs-2496ED?logo=docker&logoColor=white)](https://github.com/WildBenji/addok-rs/pkgs/container/addok-rs)

addok-rs fait une seule chose : redresser et géocoder des adresses françaises, par fichiers entiers ou une à une, à partir de la [Base Adresse Nationale](https://adresse.data.gouv.fr) (BAN). Il ne cherche pas à être un moteur générique comme addok. Il reprend exactement la combinaison qu'utilise la BAN, addok et ses extensions pour la France (addok-fr, addok-france, addok-csv), et la grave dans le code : même normalisation du texte, même phonétique, même classement, mêmes scores.

Ce choix lui permet de faire ce travail mieux et beaucoup plus vite qu'addok et ses plugins ne l'ont jamais fait : un seul binaire, un index de 1,94 Go projeté en mémoire, tous les cœurs de la machine, des fichiers Parquet ou CSV en entrée comme en sortie, et des améliorations qu'addok n'offre pas (code postal faux rattrapé, ancienne commune propre à chaque numéro, numéro découpé, adresse la plus proche en géocodage inverse).

> 📘 Ce README dit comment obtenir un index, comment s'en servir, et pourquoi addok-rs est fait ainsi. Le détail de chaque paramètre, les exemples de clients et la mise en production sont dans le **[guide d'utilisation](HOW-TO-USE.md)**.

## Sommaire

1. [Démarrage rapide](#démarrage-rapide) : télécharger l'export de la BAN, construire l'index, s'en servir
2. [Utiliser addok-rs](#utiliser-addok-rs) : quelle interface pour quel besoin
3. [Les choix, et pourquoi](#les-choix-et-pourquoi)
4. [En bref](#en-bref), puis les [performances](#performances), les [limites d'addok](#les-autres-limites-daddok), [ce qu'apporte addok-rs](#ce-quapporte-addok-rs) et la [comparaison avec addok](#les-mêmes-réponses-quaddok)
5. [Limites](#limites), [organisation du dépôt](#organisation-du-dépôt), [développer](#développer)

---

## Démarrage rapide

Trois étapes : télécharger l'export de la BAN, construire l'index, s'en servir. Il faut Docker (ou Rust 1.88 pour compiler soi-même), et pour la construction environ 3 Go de mémoire et 4 Go de disque (5 Go avec l'export CSV).

### 1. Télécharger l'export de la BAN

```sh
mkdir -p index && cd index
curl -LO https://adresse.data.gouv.fr/data/ban/adresses/latest/addok/adresses-addok-france.ndjson.gz
# Facultatif, pour l'ancienne commune propre à chaque numéro (étape 2) :
curl -LO https://adresse.data.gouv.fr/data/ban/adresses/latest/csv/adresses-france.csv.gz
```

- **L'export Addok** (1,3 Go) est la seule entrée obligatoire. La BAN le republie chaque nuit, et il couvre la France entière, outre-mer compris.
- **L'export CSV** (0,9 Go) ne sert qu'à l'option `--numbers`. Prenez-le de la même nuit que l'export Addok.
- **L'archive « prête à l'emploi »** que la BAN publie pour addok (`addok.db`, `dump.rdb`) ne sert pas : addok-rs construit son propre index.

### 2. Construire l'index

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/data" --entrypoint addok-cli \
  ghcr.io/wildbenji/addok-rs build /data/adresses-addok-france.ndjson.gz /data/ban.addok
```

Avec l'ancienne commune propre à chaque numéro, ajoutez `--numbers /data/adresses-france.csv.gz` à la fin de la commande.

- **La construction prend environ 1 min 30 sur un seul cœur,** 3 min avec `--numbers`. Elle écrit un seul fichier, `ban.addok`, de 1,9 Go.
- **L'ancien index reste intact jusqu'au bout :** le nouveau est écrit à côté, puis renommé d'un coup.
- **Après une mise à jour d'addok-rs,** un index d'un format plus ancien est refusé avec un message qui dit de le reconstruire. C'est le cas en passant à la 0.16.

### 3. S'en servir

Servir l'index en HTTP, sur le port 7878 comme addok :

```sh
docker run -d --name addok-rs -p 7878:7878 -v "$PWD:/data:ro" ghcr.io/wildbenji/addok-rs
curl http://localhost:7878/health
curl "http://localhost:7878/search?q=8+bd+du+port+amiens&limit=1"
curl -F data=@adresses.csv -F columns=adresse -F columns=ville -F columns=code_postal \
     http://localhost:7878/search/csv -o geocodees.csv
```

Ou géocoder un fichier sur place, sans serveur, sur tous les cœurs :

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/data" --entrypoint addok-cli \
  ghcr.io/wildbenji/addok-rs batch /data/ban.addok /data/adresses.parquet /data/geocodees.parquet \
  --columns adresse,ville,code_postal
```

### Depuis les sources

```sh
cargo build --release
target/release/addok-cli build adresses-addok-france.ndjson.gz ban.addok
target/release/addok-cli batch ban.addok adresses.parquet geocodees.parquet --columns adresse,ville,code_postal
target/release/addok-cli serve ban.addok --host 0.0.0.0
```

Une première compilation prend quelques minutes. Pour une nouvelle édition de la BAN, il suffit de retélécharger l'export, de reconstruire l'index au même endroit et de redémarrer le serveur ([guide, section 9](HOW-TO-USE.md#9-mettre-à-jour-la-ban)).

---

## Utiliser addok-rs

| Besoin | Interface |
|---|---|
| Géocoder un fichier Parquet ou CSV sur la machine où il se trouve | `addok-cli batch` : ni réseau, ni découpage à gérer |
| Remplacer un addok existant sans toucher à ses clients | `POST /search/csv`, identique à addok-csv à l'octet près, défauts corrigés |
| Échanger des fichiers typés avec un autre programme | `POST /batch`, en Parquet ou en CSV, à l'aller comme au retour |
| Chercher une adresse à la fois, avec ou sans autocomplétion | `GET /search`, le GeoJSON d'addok |
| Trouver l'adresse d'une position | `GET /reverse`, `POST /reverse/csv`, `POST /reverse/batch`, `addok-cli reverse` |
| Avoir tous les numéros de l'index, tels qu'un géocodage les rendrait | `addok-cli export`, en Parquet |
| Savoir si le serveur est prêt, et sur quel index | `GET /health` |

- **Le résultat** de chaque adresse vient dans les colonnes d'addok-csv (`result_label`, `result_score`, `result_type`, `result_id`, `result_housenumber`, `result_postcode`, `result_citycode`, …). Le score va de 0 à 1 : `addok-cli batch` laisse sans résultat ce qui ne dépasse pas 0,5, réglable avec `--min-score`.
- **Les filtres d'addok** (`type`, `citycode`, `postcode`) et la **recherche autour d'un point** (`lat`, `lon`) marchent sur toutes les interfaces. Sur un fichier, chaque ligne utilise ses propres colonnes.
- **Les améliorations** sont désactivées par défaut, pour répondre comme addok tant qu'on ne demande rien. On les active par requête (`postcode_fallback`, `plain_number`, `nearest`, `result_columns`) ou, pour l'ancienne commune propre à chaque numéro, à la construction (`--numbers`). Voir [Mieux qu'addok, à la demande](#mieux-quaddok-à-la-demande).

---

## Les choix, et pourquoi

- **Les réponses d'addok d'abord, scores compris.** Ceux qui utilisent addok règlent leurs seuils sur son échelle de scores : un classement « meilleur » qui la décalerait changerait en silence les adresses qu'ils retiennent. addok-rs donne donc les réponses d'addok, et chaque amélioration est mesurée sur des adresses réelles, puis désactivée par défaut.
- **La référence est addok 1.3.2, pas l'image Docker.** L'image `etalab/addok` embarque addok 1.0.3, figé depuis 2022. addok-rs est comparé à la pile Python à jour : addok 1.3.2, addok-fr, addok-france et addok-csv.
- **Une seule combinaison, écrite dans le code.** addok assemble son traitement à partir de plugins ; addok-rs écrit en dur la seule combinaison que la BAN utilise. C'est ce qui permet de vérifier chaque réponse face à addok, au prix de ne servir que les adresses françaises de la BAN.
- **Un seul index national, construit en une passe depuis l'export Addok.** Le classement d'addok dépend de statistiques nationales (un mot devient « courant » au-delà de 10 000 documents) : des index par département ne répondraient pas pareil. L'outre-mer est gardé pour la même raison.
- **Un fichier projeté en mémoire, en lecture seule, à la place de Redis et SQLite.** Le démarrage est instantané, tous les threads lisent le même index sans verrou, et une nouvelle édition de la BAN est un nouveau fichier qui remplace l'ancien d'un coup.
- **Des ex æquo départagés par une règle fixe** : le score, puis l'importance, puis l'identifiant BAN. addok s'en remet au hasard ; addok-rs donne toujours la même réponse à la même requête.
- **Les défauts d'addok-csv sont corrigés, pas reproduits :** un séparateur mal deviné, un fichier refusé pour une seule ligne trop longue, `result_street` toujours vide.
- **Du CSV de la BAN, seule l'ancienne commune de chaque numéro est prise ; le code postal reste celui de la voie.** L'export Addok donne à tous les numéros d'une voie l'ancienne commune et le code postal de la voie. Les deux exports de la BAN ont été comparés sur 26 millions de numéros :
  - **pour l'ancienne commune, le CSV a raison :** les contours officiels des communes déléguées lui donnent raison 94 fois sur 100, contre 4 pour l'export Addok. `--numbers` la prend ;
  - **pour le code postal, aucun des deux n'est meilleur :** confronté aux codes postaux que déclarent les entreprises aux mêmes adresses (SIRENE), celui du CSV n'est juste qu'une fois sur deux là où les exports divergent. Sa source n'est plus mise à jour depuis 2023, et le géocodeur de l'État répond lui aussi celui de la voie. addok-rs garde celui de la voie, jusqu'à ce que la BAN publie un code postal par adresse tiré de sa nouvelle source.

---

## En bref

| | addok (Python) | addok-rs |
|---|---|---|
| **Débit de bout en bout**, `/search/csv`, requêtes de 1 000 lignes | 992 adresses/s | **40 700 à 47 800 adresses/s** |
| **Géocodage d'un fichier Parquet** (100 000 lignes, lecture et écriture comprises) | impossible sans conversion en CSV | **44 745 adresses/s**, sans serveur |
| **Index** | 5,2 Go dans Redis + 2,3 Go dans SQLite | **1,94 Go**, un seul fichier |
| **Démarrage**, index prêt à répondre | 21 s à chaud, 102 s à froid | **moins d'une milliseconde** |
| **Construction de l'index, France entière** | 21 min, plafonnée par Redis | **90 s**, sur un seul cœur |
| **À faire tourner** | gunicorn, ses workers Python, Redis et SQLite | **un seul binaire** |
| **Réponses identiques à addok 1.3.2** (88 811 requêtes réelles) | — | **99,86 %**, chaque écart expliqué |

*Mesures faites sur un MacBook M1 Pro à 8 cœurs avec 100 000 adresses postales françaises réelles, saisies à la main, dans leur ordre d'origine (département par département). Le chiffre d'addok est celui de l'image `etalab/addok`. Celui d'addok-rs inclut le client HTTP, qui tournait sur la même machine.*

---

## Performances

addok donne de bonnes réponses : son classement est le fruit d'années de réglages sur les adresses françaises, et addok-rs le reprend tel quel. Ce qui le limite, c'est son architecture : Python, Redis et SQLite, pensés pour l'autocomplétion interactive plutôt que pour géocoder des millions d'adresses. Mesuré sur des adresses réelles, son temps ne part pas dans l'algorithme, mais dans les frais généraux.

| | addok | addok-rs |
|---|---|---|
| **Un cœur** | environ 105 adresses/s (un processus Python) | **9 726 adresses/s** (un thread) |
| **La machine entière** (8 cœurs) | 992 adresses/s (24 workers gunicorn, son meilleur réglage) | **45 942 adresses/s** (8 threads) |
| **Ce qui plafonne** | Redis, mono-thread : vers 1 600 adresses/s, quel que soit le nombre de cœurs | rien de partagé : le débit suit le nombre de cœurs |

*Mesures faites en processus, sans HTTP, sur un MacBook M1 Pro (6 cœurs performance, 2 cœurs efficacité), avec 100 000 adresses postales françaises réelles, saisies à la main, dans leur ordre d'origine (département par département). Le chiffre d'addok sur la machine entière est celui de l'image `etalab/addok`, mesuré de bout en bout.*

### Sur un seul cœur : environ 90 fois plus vite

Un processus addok met 9,5 ms par adresse. Presque tout ce temps part en frais généraux :

| Où passe le temps d'addok, par adresse | Part |
|---|---|
| 27 allers-retours avec Redis, chacun encodé puis décodé | 34 % |
| La comparaison de chaînes, qui reconstruit un index de n-grammes à chaque appel (93 fois par adresse) | 31 % |
| Les documents : des rues entières, avec tous leurs numéros, lues dans SQLite puis décompressées (16,7 par adresse) pour quelques champs | 26 % |
| La logique de recherche elle-même, et le traitement du texte | 8 % |

addok-rs supprime ces frais un par un. Il ne fait aucun aller-retour réseau : l'index est dans le processus. Il compte les n-grammes une seule fois, dans une table. Il lit les documents sur place, dans le fichier projeté en mémoire, et ne décode entièrement que les résultats rendus. Quant au seul vrai travail, l'intersection des listes de documents, Rust l'exécute en 13 % du temps de Redis, avec des réponses identiques sur les 405 679 intersections d'un jeu de 100 000 adresses. Il reste 0,10 ms par adresse.

### Sur plusieurs cœurs : plus de goulot d'étranglement

**addok ne peut pas utiliser plusieurs cœurs dans un même processus.** Le verrou global de l'interpréteur Python (GIL) n'y laisse avancer qu'une requête à la fois. Pour occuper la machine, on multiplie les workers gunicorn : autant de processus, chacun avec sa mémoire, ses caches et sa connexion à Redis. Et tous se partagent **un seul Redis, mono-thread**, qui devient le goulot :

- **à 992 adresses/s,** il occupe déjà 62 % de son cœur ; même avec un moteur de recherche qui ne coûterait rien, il plafonnerait vers 1 600 adresses/s ;
- **sur des adresses en ordre aléatoire,** il monte à 81 % de son cœur dès 597 adresses/s, et sa file d'attente retient les 24 workers ;
- **ajouter des workers ou des cœurs n'y change rien :** de 8 à 16 processus, addok ne gagne que 15 %.

**addok-rs n'a rien à partager.** Tous ses threads lisent le même index, en lecture seule, projeté une seule fois en mémoire : il n'y a ni verrou, ni processus à multiplier, ni serveur central. Chaque requête occupe un cœur, et le débit monte avec le nombre de cœurs :

| Threads | 1 | 2 | 4 | 6 | 8 |
|---|---|---|---|---|---|
| **Adresses/s** | 9 726 | 19 052 | 33 593 | 45 300 | 45 942 |
| **Gain sur un thread** | ×1 | ×2,0 | ×3,5 | ×4,7 | ×4,7 |

La montée est presque linéaire sur les 6 cœurs performance du M1 Pro ; les 2 cœurs efficacité n'ajoutent presque rien. Rien dans l'architecture ne fait goulot : sur une machine avec plus de cœurs, le débit devrait continuer de les suivre, ce qui reste à mesurer. Le débit de bout en bout suit : de 40 700 à 47 800 adresses/s en HTTP, et 44 745 adresses/s avec `addok-cli batch`, lecture et écriture du Parquet comprises.

---

## Les autres limites d'addok

### Redis et SQLite à exploiter

- **Tout l'index doit tenir en mémoire vive** dans Redis, et être rechargé à chaque démarrage : 21 s à chaud, 102 s à froid, pendant lesquelles le service ne répond pas.
- **Mettre à jour la BAN interrompt le service,** le temps de recharger Redis et de remplacer la base SQLite.
- **Construire l'index prend 21 minutes,** et Redis, mono-thread, est là encore le goulot : à la fin, il tourne à 100 % pendant que les workers d'import attendent.

### Des réponses qui dépendent du hasard

- **L'ordre des ex æquo est laissé au hasard :** il dépend de la graine de hachage de Python et des identifiants internes que Redis attribue à la construction. Entre deux redémarrages ou deux constructions de l'index, addok change son meilleur résultat sur 80 requêtes réelles sur 88 811.

### L'image Docker figée

- **L'image `etalab/addok` embarque addok 1.0.3, figé depuis 2022.** Elle n'a pas trois ans de corrections amont : 66 types de voie reconnus au lieu d'environ 38, libellés des communes fusionnées, règles phonétiques réécrites.
- **L'archive de la BAN prête à l'emploi est indexée avec les anciennes règles phonétiques.** On ne peut donc pas l'utiliser avec un addok à jour sans reconstruire l'index : 21 minutes.

### Les défauts d'addok-csv

- **Le séparateur est parfois mal deviné :** une adresse comme `2 RUE L 'EST ' B` lui fait prendre l'espace pour séparateur. La requête est alors refusée avec ses 1 000 lignes, ce qui arrive à environ une requête sur cent sur des données réelles.
- **Une seule ligne de plus de 200 caractères fait refuser tout le fichier,** avec l'erreur 413.
- **La colonne `result_street` est toujours vide.**
- **Il ne connaît que le CSV :** tout est converti en texte, à l'aller comme au retour.
- **Ses filtres ne fonctionnent plus** avec addok 1.3.2 : addok-csv 1.1.0 échoue dès qu'on lui en passe un.

---

## Ce qu'apporte addok-rs

### Performances

- **Environ 90 fois plus vite sur un cœur, et 46 fois plus sur la machine entière,** sans goulot partagé ([ci-dessus](#performances)).

### Exploitation

- **Un seul binaire, un seul fichier d'index.** Il n'y a ni Redis ni SQLite à dimensionner, à superviser ou à sauvegarder.
- **Un démarrage instantané :** l'index est projeté en mémoire, pas chargé.
- **Une mise à jour de la BAN sans interruption.** Le nouvel index est construit à côté de l'ancien en 90 s, puis le remplace d'un coup. Le serveur continue de répondre pendant la construction, et son redémarrage est instantané.
- **Une image Docker publique,** pour amd64 et arm64, qui ne contient que le binaire. L'index est monté de l'extérieur : une nouvelle édition de la BAN, c'est un nouveau fichier, pas une nouvelle image.
- **`GET /health`** répond tout de suite, même sous charge, avec le nombre de documents de l'index chargé et la version.

### Interfaces

- **`POST /search/csv` reproduit addok-csv à l'octet près,** moins ses trois défauts. Un client d'addok existant passe à addok-rs en changeant seulement l'URL.
- **`GET /search` rend le GeoJSON d'addok,** pour une adresse à la fois, autocomplétion comprise.
- **La recherche autour d'un point** (`lat`, `lon`) sur toutes les interfaces : sur un fichier, chaque ligne est cherchée autour de son propre point, comme dans addok-csv.
- **Le géocodage inverse d'addok,** `GET /reverse` et `POST /reverse/csv`, et sur un fichier entier, `POST /reverse/batch` et `addok-cli reverse`.
- **`POST /batch` prend du Parquet ou du CSV et rend du Parquet ou du CSV.** Les colonnes d'origine gardent leur type, et les résultats sont typés : scores et coordonnées en nombres, `null` en l'absence de résultat.
- **`addok-cli batch` géocode un fichier entier sans serveur,** sur tous les cœurs.
- **Les filtres d'addok** (`type`, `citycode`, `postcode`) sur toutes les interfaces. Sur un fichier, chaque ligne est filtrée par la valeur de ses propres colonnes, ce qu'addok-csv 1.1.0 ne sait plus faire. Ils donnent les réponses d'addok 1.3.2 sous les mêmes filtres : 99,87 % de réponses identiques sur 540 226 recherches filtrées, chaque écart expliqué.
- **Une ligne invalide n'est plus fatale.** Une adresse trop longue reste seule sans résultat, et un en-tête `X-Addok-Warning` dit laquelle.

### Des réponses reproductibles

- **Les ex æquo sont départagés par une règle explicite et documentée :** le score, puis l'importance, puis l'identifiant BAN. Avec le même index, la même requête donne toujours la même réponse, d'un redémarrage à l'autre et d'une machine à l'autre sous le même système. Entre macOS et Linux, un score calculé autour d'un point peut différer au dernier chiffre, comme chez addok : la distance passe par la fonction puissance du système.
- **Les règles sont celles d'addok 1.3.2,** la version amont la plus récente, et non celles de l'image de 2022.

### Mieux qu'addok, à la demande

Chaque amélioration est désactivée par défaut, afin qu'addok-rs réponde comme addok tant qu'on ne demande rien d'autre : les quatre premières se demandent par requête, la dernière à la construction de l'index. Chacune a été mesurée sur des adresses réelles.

- **Le repli sur la commune quand le code postal est faux,** avec `postcode_fallback=1`. `4 RUE CLEMENT MAROT, PERPIGNAN, 66100` rend le 4 rue Clément Marot à Perpignan (66000), là où addok répond une autre rue sous le seuil. Sur 648 328 adresses réelles, il fait trouver plus de 2 000 adresses justes de plus, pour la même part de réponses justes.
- **Le numéro sans complément quand la BAN ne l'a pas,** avec `plain_number=1`. `12 BIS RUE DE LA PAIX, PARIS` rend le 12 rue de la Paix quand la BAN n'a pas le 12 bis, là où addok ne rend que la voie. Le numéro simple est à une vingtaine de mètres du numéro saisi, le point de la voie à 90 m. Sur 7,68 millions d'adresses réelles, 40 000 réponses gagnent ainsi leur numéro, sans qu'aucun score change.
- **L'adresse la plus proche en géocodage inverse,** avec `nearest=1` : là où addok ne regarde qu'aux alentours immédiats (une centaine de mètres), elle cherche dans un rayon de 5 km. À 1 km d'une adresse, addok ne répond rien une fois sur cinq ; `nearest` répond toujours, et rend la même réponse qu'addok partout où la sienne est la plus proche.
- **Le numéro découpé,** avec `result_columns` : `result_num` (`12`), `result_num_complement` tel que la BAN l'écrit (`bis`), et sa forme courte (`b`) pour rapprocher d'autres données.
- **L'ancienne commune propre à chaque numéro,** avec `--numbers` à la construction de l'index. Dans une commune nouvelle, addok donne à tous les numéros d'une voie l'ancienne commune de sa première adresse ; addok-rs donne à chacun la sienne, lue dans l'export CSV de la BAN. Sur la BAN du 24 novembre 2026, 19 178 numéros changent d'ancienne commune, et les contours officiels donnent raison au nouveau résultat 94 fois sur 100. Rien d'autre ne change, ni le score ni le code postal.

---

## Les mêmes réponses qu'addok

Les seuils de confiance de ceux qui utilisent addok sont réglés sur son échelle de scores : un classement « meilleur » qui décalerait les scores changerait en silence les adresses retenues. addok-rs donne donc d'abord les réponses d'addok, scores compris. Il a été comparé à la pile Python complète (addok 1.3.2, addok-fr 1.1.0, addok-france 1.2.0, addok-csv 1.1.0) sur des adresses réelles, saisies à la main.

Pour chaque requête, deux cas comptent comme une correspondance :

- **identique** : le même résultat, avec le même score au dernier chiffre près ;
- **ex æquo** : un autre résultat qui a exactement le même score.

Tout le reste est un **écart**, et chaque écart doit être expliqué. Deux ordres que la pile Python laisse au hasard les expliquent tous : le départage des ex æquo par Redis, et l'ordre dans lequel Python regroupe les mots. Dans la plupart des cas (61 écarts sur 84 pour les adresses complètes), donner à addok-rs le même ordre lui fait redonner exactement la réponse d'addok.

| Jeu de requêtes (adresses réelles) | Requêtes | Identiques | Ex æquo | Écarts, tous expliqués |
|---|---|---|---|---|
| Adresses complètes | 88 811 | 88 690 (99,86 %) | 37 | 84 |
| Sans code postal | 88 466 | 88 374 (99,90 %) | 39 | 53 |
| Sans ville | 88 067 | 87 999 (99,92 %) | 34 | 34 |

- **Le deuxième résultat** est vérifié de la même façon. addok-csv en publie le score dans `result_score_next`, et là encore, chaque écart est expliqué.
- **La sortie CSV** de `/search/csv` a été comparée octet par octet aux réponses d'addok-csv sur 100 requêtes de 1 000 lignes. Les seules différences qui ne viennent pas de la recherche sont deux des défauts corrigés.
- **Le JSON** de `/search` a été comparé à celui d'addok sur 90 128 requêtes : les mêmes adresses, autocomplétion active et non, en cours de saisie, autour d'un point proche ou lointain et sans point, sous les limites 1, 5, 10, 50 et 100 et sous plusieurs filtres, plus les cas limites des paramètres. Les 629 984 résultats que les deux donnent au même rang sont identiques, propriété par propriété, distance comprise. Sur 2 131 requêtes, la recherche diverge à un rang ou un autre : chaque écart est expliqué par les ordres qu'addok laisse au hasard.
- **Le géocodage inverse** a été comparé à celui d'addok sur 43 094 requêtes : des positions tirées de la BAN, sur une adresse, à 30 m, 300 m et 2 km, et au hasard, sous plusieurs limites et filtres, plus les cas limites des paramètres ; et sur 20 fichiers de 1 000 lignes pour `/reverse/csv` : chaque réponse est identique, à l'ordre près des adresses à égale distance.
- **addok n'est pas toujours d'accord avec lui-même.** D'une graine de hachage ou d'une construction de l'index à l'autre, il change son meilleur résultat sur 80 de ces requêtes, et son deuxième sur 210 : aucune réimplémentation ne peut faire mieux que ce seuil.

---

## Limites

addok-rs est un géocodeur **pour les adresses françaises de la BAN**, pensé pour les lots, et l'assume :

- **Ce n'est pas un géocodeur généraliste.** addok assemble son pipeline à partir de plugins déclarés dans sa configuration ; addok-rs écrit en dur la seule combinaison que la BAN utilise : phonétique et synonymes français, types de voie, compléments `bis` et `ter`, clavier AZERTY pour les fautes de frappe, schéma des documents de la BAN. Une seule combinaison, c'est ce qui permet de vérifier chaque réponse face à addok et de garder le code direct. Indexer une autre source ou un autre pays demanderait de changer le code, pas la configuration.
- **Pas d'authentification,** comme addok : le serveur est fait pour un réseau interne.

---

## Organisation du dépôt

```
crates/
  addok-core/   le moteur, sans entrées-sorties : chaîne de texte, index, recherche, géocodage inverse
  addok-cli/    la ligne de commande : build, serve, batch, reverse, export ; HTTP, CSV et Parquet
```

- **`addok-core`** ne fait aucune entrée-sortie. Il porte la chaîne de traitement du texte d'addok, l'index (un fichier de sections lu sur place, sans désérialisation, cellules géographiques comprises), la recherche et le géocodage inverse.
- **`addok-cli`** y ajoute le serveur HTTP, une transcription du module `csv` de Python (pour reproduire addok-csv à l'octet près, défauts corrigés exceptés) et la lecture et l'écriture de Parquet.

---

## Développer

```sh
cargo build --release                                    # le binaire : target/release/addok-cli
cargo test --workspace                                   # tests unitaires, en quelques secondes
cargo clippy --workspace --all-targets -- -D warnings    # aucun avertissement toléré
```

---

## Pour aller plus loin

- **[HOW-TO-USE.md](HOW-TO-USE.md)** : le guide d'utilisation.
- **[CHANGELOG.md](CHANGELOG.md)** : l'historique des versions.

## Licence

Le code d'addok-rs est publié sous [licence MIT](LICENSE), © 2026 Klarsen. La chaîne de traitement du texte est portée d'addok, addok-fr et addok-france, et `synonyms.txt` est repris d'addok-fr, tous sous licence MIT, © DINUM/Etalab ([`LICENSE-addok`](crates/addok-core/src/text/LICENSE-addok)).

Données : © Base Adresse Nationale, sous [Licence Ouverte 2.0](https://www.etalab.gouv.fr/licence-ouverte-open-licence/).
