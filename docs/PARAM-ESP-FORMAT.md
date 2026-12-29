# Format `PARAM ESP` — configuration JSON pour BOB-DSP (ESP32)

Ce document décrit le fichier **`bob_dsp_config.json`** produit par l'export « PARAM ESP » de
BOB-ADAU-DSP (schéma **v1**) : son rôle dans la chaîne `BOB-ADAU-DSP` → `BOB-DSP`, la
spécification complète de chaque champ, un exemple réaliste, le mapping des widgets vers
l'interface web de l'ESP32 et les séquences I2C exactes (SafeLoad et lecture des VU-mètres).

---

## 1. Rôle du fichier dans le workflow

```
┌──────────────────────┐   .dat + EEPROM   ┌──────────────┐   I2C (0x34)   ┌──────────────┐
│   BOB-ADAU-DSP       │ ─────────────────>│  ADAU1701    │<===============>│  BOB-DSP     │
│   (éditeur, PC)      │                   │  (DSP 1701)  │                │  (ESP32)     │
│                      │  bob_dsp_config   └──────────────┘                └──────────────┘
│                      │ ────────────────────────────────────────────────────────>│
└──────────────────────┘   (JSON v1, embarqué ou déposé sur le FS de l'ESP32)     │
                                                                    interface web + pilotage
```

- **BOB-ADAU-DSP** (éditeur Rust, sur PC) compile le schéma en programme ADAU1701 : il écrit le
  programme et l'image EEPROM (auto-démarrage), `PARAM.h` (adresses pour un firmware C) et,
  depuis l'export **PARAM ESP**, le JSON `bob_dsp_config.json`.
- **BOB-DSP** (firmware ESP32) est maître I2C du bus de contrôle de l'ADAU1701 (adresse 7 bits
  `0x34`). Il n'a pas besoin de recompiler le DSP : il lit le JSON au démarrage pour :
  1. construire automatiquement son **interface web** (curseurs, EQ, crossover, sélecteurs…),
  2. connaître les **adresses Parameter RAM** et les **valeurs par défaut** de chaque contrôle,
  3. connaître les **mots de capture** (`capture_word`) des VU-mètres à interroger sur `0x081A`.
- Le JSON **ne contient pas le programme DSP** : celui-ci vit dans l'image EEPROM (auto-démarrage)
  ou est téléchargé séparément. Le JSON ne décrit que ce qui est **pilotable à chaud** (Parameter
  RAM, 1024 mots) et **lisible à chaud** (Data Capture). Il en fournit seulement l'empreinte
  (`boot_size`, `boot_crc32`) et la position du bloc Parameter RAM (`boot_param_ram_offset`,
  `boot_param_ram_words`) pour qu'un patcheur EEPROM (BOB-PROG-DSP) retouche l'image en place et
  vérifie que les deux fichiers sont issus de la même compilation (voir §2.5).
- Le même compilateur produit `PARAM.h` et le JSON : les adresses, formats et valeurs par défaut
  sont donc **strictement identiques** (même `spi_map`, même allocation Parameter RAM, même
  `capture_word` calculé par le compilateur).
- Nom recommandé côté firmware : **`bob_dsp_config.json`** (racine du FS LittleFS/SPIFFS de
  l'ESP32). L'éditeur exporte en une fois le JSON `<nom_du_projet>_ESP.json` et l'image Self-Boot
  associée `<nom_du_projet>_ESP.bin` (même compilation : `boot_size` / `boot_crc32` décrivent
  exactement ce `.bin`) dans `~/Documents/BOB-ADAU-DSP` (créé s'il manque, écrasement demandé en
  confirmation si l'un des fichiers existe déjà, popup de confirmation après création) ; c'est le
  firmware qui décide du chemin où il dépose/charge les fichiers
  (l'import sur l'ESP32 les renomme `bob_dsp_config.json` et `adau_boot.bin`).

---

## 2. Spécification du schéma v1

Racine : un objet JSON pretty-printed (2 espaces), terminé par un saut de ligne.

| Champ | Type | Description |
|---|---|---|
| `schema_version` | entier | Version du schéma. **`1`** pour ce format. Le firmware doit refuser toute version inconnue. |
| `generator` | chaîne | Toujours `"BOB-ADAU-DSP"`. |
| `project` | chaîne | Nom du document source (ex. `"system_2_1_sub_pot.adauproj"`, ou `"Untitled"`). |
| `compiler_mode` | chaîne | Mode du compilateur : `"optimised"` (adresses propres à l'éditeur) ou `"compatible"` (adresses de SigmaStudio) — même information que le commentaire `Compiler:` de `PARAM.h`. Les adresses de `params[]` en dépendent. |
| `sample_rate` | entier | Fréquence d'échantillonnage en Hz (`48000` pour l'ADAU1701). |
| `i2c_addr_7bit` | entier | Adresse I2C 7 bits de l'ADAU1701 : **`52`** (`0x34`). |
| `i2c_addr_hex` | chaîne | Même adresse en hexadécimal : `"0x34"`. |
| `safeload` | objet | Registres SafeLoad (voir ci-dessous). |
| `memory` | objet | Occupation des mémoires du DSP en mots (voir ci-dessous). |
| `boot_size` | entier | Taille exacte en octets de l'image Self-Boot `adau_boot.bin` (voir §2.5). |
| `boot_crc32` | entier | CRC-32 IEEE 802.3 des `boot_size` octets de l'image (voir §2.5). |
| `boot_crc32_hex` | chaîne | Même CRC en `"0x%08X"` (voir §2.5). |
| `boot_param_ram_offset` | entier | Offset octet du début des données du bloc Parameter RAM (`address == 0x000000`) dans l'image (voir §2.5). |
| `boot_param_ram_words` | entier | Nombre de mots 32 bits dans ce bloc (voir §2.5). |
| `controls` | tableau | Blocs pilotables du schéma, dans l'ordre du document (voir ci-dessous). |
| `meters` | tableau | Points de lecture temps réel (VU-mètres, sondes), voir ci-dessous. |

### 2.1 `safeload`

| Champ | Type | Valeur | Description |
|---|---|---|---|
| `data_regs` | tableau de chaînes | `["0x0810","0x0811","0x0812","0x0813","0x0814"]` | 5 registres de données SafeLoad, 5 octets chacun (`[0x00, w3, w2, w1, w0]`). |
| `addr_regs` | tableau de chaînes | `["0x0815","0x0816","0x0817","0x0818","0x0819"]` | 5 registres d'adresse SafeLoad, 2 octets big-endian chacun (adresse Parameter RAM du mot). |
| `core_ctrl_reg` | chaîne | `"0x081C"` | Registre de contrôle du cœur DSP (2 octets big-endian). |
| `ist_bit` | entier | `5` | Bit *Initiate Safeload Transfer* dans `core_ctrl_reg` (`1 << 5 = 0x0020`). Écrire `core | (1 << ist_bit)` déclenche le transfert ; le bit s'auto-efface. |

### 2.2 `memory`

| Champ | Type | Description |
|---|---|---|
| `program_used` / `program_max` | entiers | Mots de Program RAM utilisés / capacité (`1024`). |
| `param_used` / `param_max` | entiers | Mots de Parameter RAM utilisés / capacité (`1024`). |
| `data_used` / `data_max` | entiers | Mots de Data RAM utilisés / capacité (`2048`). |

Utile pour l'UI de diagnostic du firmware (barres d'occupation, contrôle de cohérence).

### 2.3 `controls[]`

Chaque entrée décrit un bloc pilotable :

> Les blocs `Native.LevelMeter` sont **exclus de `controls`** : un VU-mètre ne génère pas de carte
de réglage sur l'ESP32 et n'apparaît que dans `meters`. Si plusieurs entrées d'un même tableau
(`controls` ou `meters`) partagent exactement le même `label`, l'export ajoute automatiquement
` 1`, ` 2`, ` 3`… dans l'ordre d'apparition (les labels déjà uniques restent inchangés).

| Champ | Type | Description |
|---|---|---|
| `id` | chaîne | Identifiant **slug** unique et stable dans le document (minuscules ASCII, `_`). Ex. `"gain"`, `"eq_1"`, `"crossover_2_way"`. En cas de doublon, un suffixe (id de nœud) est ajouté. |
| `label` | chaîne | Nom lisible du bloc tel qu'affiché dans l'éditeur (ex. `"EQ 1"`). En cas de doublon exact dans `controls`, suffixé ` 1`, ` 2`… dans l'ordre d'apparition. |
| `block_type` | chaîne | Type interne du bloc : classe DSP (`"Gain1940Alg"`, `"EQ1940Single"`, `"Native.Gain"`…), ou `"Input"`, `"Output"`, `"Group"`, `"PortIn"`, `"PortOut"`, `"Internal"`. Un contrôle n'a jamais `"Native.LevelMeter"` (ces blocs sont exclus de `controls`, voir ci-dessus). |
| `widget` | chaîne | Type de contrôle web recommandé : `slider_db`, `toggle`, `eq`, `crossover`, `select`, `numeric`, `params` (voir §4). |
| `ui_params` | tableau | Paramètres **métier** courants du bloc, en unités humaines (voir ci-dessous). Peut être vide. |
| `params` | tableau | Registres Parameter RAM associés (voir ci-dessous), dans l'ordre d'allocation du compilateur. Peut être vide (ex. bloc ne portant qu'un point de capture, sans coefficient propre). |

#### `ui_params[]`

Décrit ce que l'utilisateur manipule (fréquence, gain dB, Q, mute, seuil…). Sert à générer les
libellés, bornes et unités des widgets ; ne contient **pas** d'adresse.

| Champ | Type | Présence | Description |
|---|---|---|---|
| `name` | chaîne | toujours | Nom du paramètre (ex. `"gain_db"`, `"Band 1 Frequency"`, `"Corner Low"`). |
| `value` | nombre | toujours | Valeur courante au moment de l'export (unités humaines). |
| `min`, `max` | nombres | optionnels | Bornes du widget ; omis si le paramètre n'est pas borné (ex. `Freq`/`Gain`/`Q` d'un EQ SigmaStudio ou `Corner …` d'un crossover de l'éditeur ; les contrôles natifs et les champs de réglage exportent toujours leurs bornes). |
| `unit` | chaîne | optionnel | Unité (`"dB"`, `"Hz"`, `"dB/s"`, …) ; omis pour les valeurs sans dimension (Q, index). |
| `options` | tableau de chaînes | optionnel | Noms d'affichage des valeurs autorisées, dans l'ordre des index (`select` : les libellés des entrées du multiplexeur renommées dans l'éditeur, ex. `["Casque", "Input 2", "HP", "Sub"]`). Omis tant que toutes les entrées gardent leur nom par défaut. |

#### `params[]`

Un enregistrement par mot de Parameter RAM pilotable. C'est la table de vérité pour l'écriture.

| Champ | Type | Description |
|---|---|---|
| `name` | chaîne | Nom du coefficient dans le bloc (ex. `"gain"`, `"b0"`, `"select"`). |
| `addr` | entier | Adresse Parameter RAM décimale (`0..1023`). |
| `addr_hex` | chaîne | Même adresse en hexadécimal 4 chiffres : `"0x0001"`. |
| `format` | chaîne | Encodage du mot : `"5.23"` (coefficient signé virgule fixe) ou `"int28"` (entier signé 28 bits, sélecteurs / index). |
| `default_value` | nombre | Valeur décodée du mot par défaut tel que compilé. |
| `default_raw_hex` | chaîne | Mot brut 32 bits tel qu'écrit en Parameter RAM (big-endian), 8 chiffres hex : `"0x00800000"`. |

**Formats :**

- **`5.23`** : entier signé 32 bits, 23 bits fractionnaires. `valeur = i32(raw) / 8388608.0`
  (`1.0 = 0x00800000`, plage `[-256.0, +256.0)`). Conversion inverse :
  `raw = (valeur * 8388608.0).round() as i32` puis big-endian.
- **`int28`** : entier signé 28 bits stocké dans le mot 32 bits (sélecteur de mux, index de
  `Switch/Case`). `valeur = i32(raw)` (le mot est écrit tel quel, big-endian). Pour un gain en
  dB, la conversion dB → linéaire est `lin = 10^(dB / 20)` avant passage en `5.23`.

### 2.4 `meters[]`

Chaque entrée est un point capturable par l'ADAU1701 via le registre **Data Capture 0**
(`0x081A`) : les blocs `LevelMeter` (mode `rms` ou `peak`) et toute sonde de readback que le
compilateur sait localiser (sortie de limiteur, etc.).

| Champ | Type | Description |
|---|---|---|
| `id` | chaîne | Identifiant unique : `{id du contrôle}_{tag du point}` (ex. `"level_meter_level"` ; si le point n'a pas de tag : `{id}_meter`), dédoublonné par `_2`, `_3`… |
| `label` | chaîne | Libellé lisible : `"{label du contrôle} {tag}"` (ex. `"Limiter 1 signal"`), sauf si le label du bloc contient déjà `Level Meter` (comparaison insensible à la casse) : le suffixe redondant est alors omis (`"Level Meter"`, auto-numéroté `"Level Meter 1"`, `"Level Meter 2"`… en cas de doublon). |
| `mode` | chaîne | `"rms"` ou `"peak"` : représentation souhaitée pour l'affichage (ballistique côté ESP32 : RMS ou crête). Défaut `"peak"` si le bloc ne précise pas de mode (seuls les blocs `Native.LevelMeter` portent un mode explicite). |
| `capture_reg` | chaîne | `"0x081A"` (Data Capture 0). |
| `capture_word` | entier | Mot 16 bits à écrire dans `capture_reg` : `((pc & 0x03FF) << 2) | (rs & 0x03)`. **Contient déjà l'offset +4** appliqué par le compilateur. |
| `capture_word_hex` | chaîne | Même mot en hexadécimal 4 chiffres (ex. `"0x00AA"`). |
| `format` | chaîne | Toujours `"5.19"` : la lecture renvoie 3 octets signés, 19 bits fractionnaires (`valeur = signed24 / 524288.0`). |
| `pc_offset_applied` | entier | Toujours `4` : décalage matériel constant entre l'étape programme et le PC réellement capturé par la puce (`PC_capture = PC_programme + 4`). **Informatif** : le compilateur l'a déjà inclus dans `capture_word` ; l'ESP32 ne doit rien ajouter. |

**Décodage de `capture_word`** (pour le diagnostic) :
`pc = capture_word >> 2` (étape programme réelle, offset inclus), `rs = capture_word & 3`
(`0` = X input, `1` = Y input, `2` = `MAC_out` / sortie d'accumulateur, `3` = `Accum_fback`).
Le compilateur utilise en pratique `RS = 2` pour les VU-mètres (valeur de l'accumulateur).

### 2.5 `compiler_mode` et métadonnées de l'image Self-Boot (`boot_*`)

Ces champs racine complètent le schéma v1 de façon **rétrocompatible** (`schema_version` reste
`1`) : ils donnent à un patcheur EEPROM (BOB-PROG-DSP) de quoi vérifier qu'un `PARAM ESP` et une
image `adau_boot.bin` proviennent de la **même compilation**, puis de localiser le bloc Parameter
RAM à retoucher.

| Champ | Type | Description |
|---|---|---|
| `compiler_mode` | chaîne | Mode du compilateur : `"optimised"` (adresses propres à l'éditeur) ou `"compatible"` (adresses de SigmaStudio). Même information que le commentaire `Compiler:` de `PARAM.h` ; les adresses de `params[]` en dépendent. |
| `boot_size` | entier | Taille exacte en octets de l'image Self-Boot `adau_boot.bin` (`CompiledProgram::eeprom_image(hw)`), telle qu'écrite dans l'EEPROM à l'offset 0. |
| `boot_crc32` | entier non signé | CRC-32 IEEE 802.3 des `boot_size` octets de l'image. |
| `boot_crc32_hex` | chaîne | Même CRC en `"0x%08X"` (ex. `"0x9045E02B"`). |
| `boot_param_ram_offset` | entier | Offset octet du **début des données** du message « write » de Parameter RAM (`address == 0x000000`) dans l'image, déterminé en analysant les messages du fichier (jamais codé en dur ; `70` dans l'image canonique actuelle). |
| `boot_param_ram_words` | entier | Nombre de mots 32 bits dans ce bloc (`data.len() / 4`) ; égal à `max(memory.param_used, 1)` pour l'image canonique. |

Le mot `N` de Parameter RAM se trouve donc aux octets `boot_param_ram_offset + 4*N` (4 octets
big-endian) de l'image, tant que `N < boot_param_ram_words`.

**CRC-32 IEEE 802.3** (même algorithme que zlib/gzip/PNG), calculé sur les octets bruts de
`adau_boot.bin` : polynôme réfléchi `0xEDB88320`, valeur initiale `0xFFFFFFFF`, XOR final
`0xFFFFFFFF`.

```
crc = 0xFFFFFFFF
for b in image:
    crc ^= b
    repeat 8 times:
        crc = (crc >> 1) ^ (0xEDB88320 & (0 - (crc & 1)))
return crc ^ 0xFFFFFFFF
```

Vecteur de contrôle : `crc32("123456789") = 0xCBF43926`. L'image `adau_boot.bin` elle-même ne
contient **aucun** checksum : le contrôle se fait sur le fichier complet avec `boot_crc32`.

L'image dépend à la fois du programme compilé, du mode compilateur et de la configuration
matérielle (registres `0x0800..`, `0x081C..`) : le `bob_dsp_config.json` doit être exporté avec le
même document, le même mode et la même configuration matérielle que l'`adau_boot.bin` qu'il décrit.

---

## 3. Exemple JSON réaliste complet

Projet `system_2_1_sub_pot.adauproj` : une voie de gain, un EQ 1 bande, un crossover 2 voies,
un sélecteur d'entrée (`int28`), un mute (`toggle`), un VU-mètre RMS et une sonde de limiteur.

```json
{
  "schema_version": 1,
  "generator": "BOB-ADAU-DSP",
  "project": "system_2_1_sub_pot.adauproj",
  "compiler_mode": "optimised",
  "sample_rate": 48000,
  "i2c_addr_7bit": 52,
  "i2c_addr_hex": "0x34",
  "safeload": {
    "data_regs": [
      "0x0810",
      "0x0811",
      "0x0812",
      "0x0813",
      "0x0814"
    ],
    "addr_regs": [
      "0x0815",
      "0x0816",
      "0x0817",
      "0x0818",
      "0x0819"
    ],
    "core_ctrl_reg": "0x081C",
    "ist_bit": 5
  },
  "memory": {
    "program_used": 96,
    "program_max": 1024,
    "param_used": 24,
    "param_max": 1024,
    "data_used": 64,
    "data_max": 2048
  },
  "boot_size": 5397,
  "boot_crc32": 2420498475,
  "boot_crc32_hex": "0x9045E02B",
  "boot_param_ram_offset": 70,
  "boot_param_ram_words": 24,
  "controls": [
    {
      "id": "gain",
      "label": "Gain",
      "block_type": "Native.Gain",
      "widget": "slider_db",
      "ui_params": [
        {
          "name": "gain_db",
          "value": -6.0,
          "min": -60.0,
          "max": 12.0,
          "unit": "dB"
        }
      ],
      "params": [
        {
          "name": "gain",
          "addr": 0,
          "addr_hex": "0x0000",
          "format": "5.23",
          "default_value": 0.5011873245,
          "default_raw_hex": "0x004026E8"
        }
      ]
    },
    {
      "id": "eq_1",
      "label": "EQ 1",
      "block_type": "EQ1940Single",
      "widget": "eq",
      "ui_params": [
        {
          "name": "Band 1 Frequency",
          "value": 1000.0,
          "min": 20.0,
          "max": 20000.0,
          "unit": "Hz"
        },
        {
          "name": "Band 1 Gain",
          "value": 0.0,
          "min": -12.0,
          "max": 12.0,
          "unit": "dB"
        },
        {
          "name": "Band 1 Q",
          "value": 0.707,
          "min": 0.1,
          "max": 10.0
        }
      ],
      "params": [
        {
          "name": "b0",
          "addr": 1,
          "addr_hex": "0x0001",
          "format": "5.23",
          "default_value": 1.0,
          "default_raw_hex": "0x00800000"
        },
        {
          "name": "b1",
          "addr": 2,
          "addr_hex": "0x0002",
          "format": "5.23",
          "default_value": 0.0,
          "default_raw_hex": "0x00000000"
        },
        {
          "name": "b2",
          "addr": 3,
          "addr_hex": "0x0003",
          "format": "5.23",
          "default_value": 0.0,
          "default_raw_hex": "0x00000000"
        },
        {
          "name": "a1",
          "addr": 4,
          "addr_hex": "0x0004",
          "format": "5.23",
          "default_value": 0.0,
          "default_raw_hex": "0x00000000"
        },
        {
          "name": "a2",
          "addr": 5,
          "addr_hex": "0x0005",
          "format": "5.23",
          "default_value": 0.0,
          "default_raw_hex": "0x00000000"
        }
      ]
    },
    {
      "id": "crossover_2_way",
      "label": "Crossover 2-way",
      "block_type": "CrossoverFilter2WayAlgDP",
      "widget": "crossover",
      "ui_params": [
        {
          "name": "Corner Low",
          "value": 80.0,
          "min": 20.0,
          "max": 500.0,
          "unit": "Hz"
        },
        {
          "name": "Corner High",
          "value": 2000.0,
          "min": 500.0,
          "max": 20000.0,
          "unit": "Hz"
        }
      ],
      "params": [
        {
          "name": "low_b0",
          "addr": 6,
          "addr_hex": "0x0006",
          "format": "5.23",
          "default_value": 0.5,
          "default_raw_hex": "0x00400000"
        },
        {
          "name": "low_b1",
          "addr": 7,
          "addr_hex": "0x0007",
          "format": "5.23",
          "default_value": -0.5,
          "default_raw_hex": "0xFFC00000"
        },
        {
          "name": "high_b0",
          "addr": 8,
          "addr_hex": "0x0008",
          "format": "5.23",
          "default_value": 0.25,
          "default_raw_hex": "0x00200000"
        },
        {
          "name": "high_a1",
          "addr": 9,
          "addr_hex": "0x0009",
          "format": "5.23",
          "default_value": 0.25,
          "default_raw_hex": "0x00200000"
        }
      ]
    },
    {
      "id": "input_select",
      "label": "Input Select",
      "block_type": "IndexMux",
      "widget": "select",
      "ui_params": [
        {
          "name": "select",
          "value": 0.0,
          "min": 0.0,
          "max": 1.0,
          "options": ["ADC", "SDIN0"]
        }
      ],
      "params": [
        {
          "name": "select",
          "addr": 10,
          "addr_hex": "0x000A",
          "format": "int28",
          "default_value": 0.0,
          "default_raw_hex": "0x00000000"
        }
      ]
    },
    {
      "id": "mute",
      "label": "Mute",
      "block_type": "MuteCell",
      "widget": "toggle",
      "ui_params": [
        {
          "name": "mute",
          "value": 0.0,
          "min": 0.0,
          "max": 1.0
        }
      ],
      "params": [
        {
          "name": "mute",
          "addr": 11,
          "addr_hex": "0x000B",
          "format": "5.23",
          "default_value": 0.0,
          "default_raw_hex": "0x00000000"
        }
      ]
    }
  ],
  "meters": [
    {
      "id": "level_meter_level",
      "label": "Level Meter",
      "mode": "rms",
      "capture_reg": "0x081A",
      "capture_word": 170,
      "capture_word_hex": "0x00AA",
      "format": "5.19",
      "pc_offset_applied": 4
    },
    {
      "id": "limiter_1_signal",
      "label": "Limiter 1 signal",
      "mode": "peak",
      "capture_reg": "0x081A",
      "capture_word": 362,
      "capture_word_hex": "0x016A",
      "format": "5.19",
      "pc_offset_applied": 4
    }
  ]
}
```

Notes sur l'exemple :

- Le `Level Meter` n'apparaît pas dans `controls` (exclusion des `Native.LevelMeter`) : il n'est
  présent que dans `meters`.
- `capture_word = 170` (`0x00AA`) : `pc = 170 >> 2 = 42` (étape programme réelle, offset +4
  inclus → instruction productrice à l'étape 38), `rs = 2` (`MAC_out`).
- `capture_word = 362` (`0x016A`) : `pc = 90`, `rs = 2`.
- Les noms de coefficients (`gain`, `b0`…) et le type exact des blocs dépendent du schéma ; le
  firmware doit se fier aux champs `id`, `widget`, `params[].addr`, `format` et `default_raw_hex`.
- Les champs `compiler_mode` et `boot_*` de cet exemple proviennent d'un export réel : leurs
  valeurs changent dès que le schéma, le mode compilateur ou la configuration matérielle change
  (voir §2.5).

---

## 4. Mapping recommandé `widget` → composants web (ESP32)

| `widget` | Composant web typique | Source des valeurs | Écriture côté ESP32 |
|---|---|---|---|
| `slider_db` | Curseur `<input type="range">` + affichage dB (pas 0,1 dB) | `ui_params` (`gain_db`, `min`, `max`, `unit`) | Convertir dB → linéaire `10^(dB/20)`, encoder en `5.23` (voir §5.1), SafeLoad sur le(s) `params[]` du bloc. |
| `toggle` | Interrupteur / case à cocher | `ui_params` (`value` 0/1) | Écrire `0.0` ou `1.0` en `5.23` (`0x00000000` / `0x00800000`) sur le `param` associé. |
| `eq` | Courbe / banc de curseurs par bande (fréquence, gain, Q) | `ui_params` par bande (`Band N Frequency/Boost/Width/Gain` pour l'EQ natif, `Freq`/`Gain`/`Q` pour un EQ SigmaStudio) + `params[]` (coefficients biquad) | Recalculer les coefficients biquad (RBJ) depuis `freq/gain/Q`, puis SafeLoad des 5 coefficients d'un même biquad dans **un seul transfert** (jamais coupé). |
| `crossover` | Curseurs de fréquences de coupure (Low / Mid Low / Mid High / High) + pente/type | `ui_params` (`Corner …` en Hz) + `params[]` | Recalculer les biquads LP/HP (Butterworth/Linkwitz-Riley selon le type du bloc), SafeLoad par biquad complet (≤ 5 mots). |
| `select` | Liste déroulante `<select>` ou boutons radio | `ui_params` (index `0..N-1`, libellés `options[]` s'ils sont présents) | Encoder l'index en `int28` (mot 32 bits big-endian = entier), SafeLoad sur le `param` `int28`. |
| `numeric` | Champ numérique / curseur entier | `ui_params` (`min`, `max`, `unit`) + `params[]` | Selon `params[].format` : `5.23` (valeur réelle) ou `int28` (entier), SafeLoad. |
| `params` | Formulaire générique généré depuis `params[]` (un champ par registre, libellé `name`, valeur initiale `default_value`) | `params[]` uniquement | Écrire chaque mot modifié (format indiqué) via SafeLoad ; utile pour les blocs sans sémantique métier dédiée (delay, VU-mètre, blocs internes). |

Règles générales d'interface :

- Grouper les contrôles par `label` dans l'ordre de `controls[]` ; utiliser `id` comme clé stable
  pour l'état (localStorage, routes REST, MQTT…).
- Les valeurs initiales de l'UI viennent de `ui_params[].value` (unités humaines) ; en cas
  d'ambiguïté, `params[].default_value` / `default_raw_hex` font foi pour le DSP.
- Les VU-mètres (`meters[]`) alimentent des barres/jauges (dBFS) rafraîchies à 10–30 Hz ; le champ
  `mode` choisit la balistique (RMS lissé ou crête avec maintien).

---

## 5. Séquences I2C exactes côté ESP32

### 5.0 Trame de base (port de contrôle ADAU1701)

- Adresse I2C **7 bits** : `0x34` → écriture `0x68`, lecture `0x69`.
- Adresse de registre : **16 bits big-endian** (`reg_hi`, `reg_lo`), puis les données.
- Écriture d'un registre :
  `START | 0x68 | reg_hi | reg_lo | data[0..n] | STOP`
- Lecture de `n` octets à partir de `reg` :
  `START | 0x68 | reg_hi | reg_lo | RESTART | 0x69 | read n octets | STOP`
  (avec NACK sur le dernier octet lu).

Exemple Arduino (`Wire`) pour écrire `data` dans `reg` :

```cpp
Wire.beginTransmission(0x34);
Wire.write((uint8_t)(reg >> 8));
Wire.write((uint8_t)(reg & 0xFF));
Wire.write(data, len);
Wire.endTransmission(true);
```

### 5.1 Écriture SafeLoad (1 à 5 mots `5.23`, sans glitch)

Principe : on dépose jusqu'à 5 couples `(adresse Parameter RAM, mot 32 bits)` dans les registres
SafeLoad, puis on pose le bit `IST` pour que le DSP copie les mots entre deux passes programme
(une trame audio = 20,8 µs à 48 kHz). Les 4 octets d'un mot `5.23` sont en **big-endian** dans le
registre de données (`w3 = octet de poids fort`).

Pour un transfert de `n` mots (`1 ≤ n ≤ 5`), pour chaque slot `i = 0 .. n-1` :

1. **Données** — écrire 5 octets à `data_regs[i]` (`0x0810 + i`) :
   `[0x00, w3, w2, w1, w0]` (le préfixe `0x00` est le format 5 octets du registre).
2. **Adresse** — écrire 2 octets à `addr_regs[i]` (`0x0815 + i`) :
   `[addr_hi, addr_lo]` (adresse Parameter RAM, `0x0000`–`0x03FF`).

Puis, une seule fois pour tout le lot :

3. **Déclenchement IST** — lire (ou connaître) `core_ctrl_reg` (`0x081C`), puis y écrire
   `core | (1 << ist_bit)` en 2 octets big-endian (typiquement `0x001C | 0x0020 = 0x003C` pour
   l'ADAU1701). Le bit IST s'auto-efface après le transfert.

Exemple : régler le gain à `1.0` (`5.23` = `0x00800000`) à l'adresse `0x0000` (n = 1) :

```
écriture 0x0810 : 00 00 80 00 00      (données slot 0 : [0x00, 0x00, 0x80, 0x00, 0x00])
écriture 0x0815 : 00 00               (adresse slot 0 : 0x0000)
écriture 0x081C : 00 3C               (core 0x001C | IST 0x0020)
```

Exemple : mise à jour d'un biquad complet (`n = 5`) aux adresses `0x0001..0x0005` :

```
écriture 0x0810 : 00 b0_3 b0_2 b0_1 b0_0   +  écriture 0x0815 : 00 01
écriture 0x0811 : 00 b1_3 b1_2 b1_1 b1_0   +  écriture 0x0816 : 00 02
écriture 0x0812 : 00 b2_3 b2_2 b2_1 b2_0   +  écriture 0x0817 : 00 03
écriture 0x0813 : 00 a1_3 a1_2 a1_1 a1_0   +  écriture 0x0818 : 00 04
écriture 0x0814 : 00 a2_3 a2_2 a2_1 a2_0   +  écriture 0x0819 : 00 05
écriture 0x081C : 00 3C                     (un seul IST pour les 5 mots)
```

Règles impératives :

- **Ne jamais dépasser 5 mots par transfert** ; au-delà, faire plusieurs lots successifs (un IST
  par lot, en réutilisant les slots à partir de 0).
- **Ne jamais couper un groupe de coefficients** (les 5 coefficients d'un biquad) entre deux lots :
  le DSP tournerait une trame avec un mélange ancien/nouveau, potentiellement instable.
- Seuls les slots écrits depuis le transfert précédent sont copiés : un lot court laisse les
  autres slots intacts.
- Aucun délai explicite n'est nécessaire entre deux lots sur un bus I2C même à 400 kHz (chaque
  octet prend ~22 µs, bien plus qu'une trame audio).
- Adresses autorisées : **Parameter RAM uniquement** (`0x0000`–`0x03FF`) ; ne jamais viser le
  programme ou le Data RAM hors paramètres.
- Encodage d'une valeur `5.23` : `raw = (int32_t)lroundf(x * 8388608.0f)` saturé à `±256`, écrit
  big-endian. Exemple dB : `lin = powf(10.0f, dB / 20.0f)`, `raw = (int32_t)lroundf(lin * 8388608.0f)`.
  Pour un `int28` (sélecteur) : écrire l'entier tel quel en big-endian.

### 5.2 Lecture temps réel VU-mètre (Data Capture `0x081A`, `5.19`)

Chaque entrée `meters[]` fournit un `capture_word` **déjà corrigé** (offset PC +4 inclus) :

1. **Armer la capture** : écrire `capture_word` en 2 octets big-endian à `capture_reg`
   (`0x081A`).
2. **Laisser l'ADAU1701 échantillonner** : attendre au moins 100 µs (une trame audio = 20,8 µs
   à 48 kHz ; marge recommandée 100 µs).
3. **Lire la valeur** : lire 3 octets à `0x081A` (`b0`, `b1`, `b2`, big-endian).
4. **Décoder en `5.19`** (24 bits signés, 19 bits fractionnaires) :

```cpp
uint32_t raw = ((uint32_t)b0 << 16) | ((uint32_t)b1 << 8) | b2;
int32_t  s24 = (raw & 0x800000u) ? (int32_t)(raw | 0xFF000000u) : (int32_t)raw;
float    val = (float)s24 / 524288.0f;          // 2^19
// val est un niveau linéaire (typiquement <= 1.0 en régime nominal)
float dbfs = (val > 1e-7f) ? 20.0f * log10f(fabsf(val)) : -120.0f;  // -∞ affiché si silence
```

Exemple Arduino (`Wire`) :

```cpp
Wire.beginTransmission(0x34);
Wire.write(0x08); Wire.write(0x1A);          // registre 0x081A
Wire.write((uint8_t)(capture_word >> 8));     // mot de capture big-endian
Wire.write((uint8_t)(capture_word & 0xFF));
Wire.endTransmission(true);
delayMicroseconds(100);
Wire.beginTransmission(0x34);
Wire.write(0x08); Wire.write(0x1A);
Wire.endTransmission(false);                  // repeated START
Wire.requestFrom(0x34, 3);
uint8_t b0 = Wire.read(), b1 = Wire.read(), b2 = Wire.read();
```

Remarques :

- Le mot `capture_word` contient `(pc << 2) | rs` avec le `pc` **déjà décalé de +4** par le
  compilateur (`pc_offset_applied: 4`). Ne **pas** ajouter 4 côté ESP32.
- La lecture du VU-mètre ne modifie pas le Parameter RAM ; elle peut être répétée à 10–30 Hz par
  mètre (séquentiellement sur le bus, sans entrelacer avec un SafeLoad).
- Le format `5.19` est le mot `5.23` tronqué de ses 4 bits de poids faible (3 octets au lieu de
  4), d'où la division par `2^19` et non `2^23`.
- `mode: "rms"` ou `"peak"` indique la présentation attendue : pour `"peak"`, appliquer côté
  ESP32 un maintien (hold) et une décroissance (ex. 40 dB/s) avant affichage ; pour `"rms"`, une
  moyenne/ballistique lissée.
