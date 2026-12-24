//! The French tooltip layer for the toolbox cells — the French counterpart of the English
//! descriptions in `engine/data/param_semantics.json`. This table is NOT generated: it is
//! maintained by hand.
//!
//! - Keys: the SigmaStudio catalog class names (left column of `param_semantics.json`). They are
//!   the identity of a cell (catalog lookup, projects, `sigma100::params::schema`): do not rename
//!   them.
//! - Format: `(class, texte FR)`.
//! - Entries are added in batches. v1 covers the ~214 catalog cells eligible for the toolbox
//!   (`toolbox: show` in `param_semantics.json` — the eligible list is tracked in `NOTES-BOB.md`);
//!   families, native presets and hidden cells are deferred to v2.

/// `(SigmaStudio class, French description)`. Looked up by a linear scan in `help::fr_for`:
/// the table is small (~200 entries), no index needed.
pub(super) static FR: &[(&str, &str)] = &[
    // Gains, mutes, polarity
    (
        "SWGain1940DBAlg",
        "Rôle : gain réglable en dB appliqué au signal, avec un lissage logiciel (« slew » de type RC) : le volume change progressivement au lieu de cliquer.\nEntrées : Input Signal (le signal à atténuer ou amplifier).\nSorties : Gained Output (le signal avec le gain appliqué).\nRéglages : Gain en dB (0 dB = signal inchangé, valeurs négatives = atténuation) et Step (index 1–23) qui règle la vitesse du lissage.",
    ),
    (
        "Gain1940AlgNS",
        "Rôle : gain fixe en dB, appliqué instantanément (sans lissage) ; convient quand un claquement au changement de gain n'est pas gênant.\nEntrées : Input.\nSorties : Gained Output.\nRéglages : Gain en dB (0 = inchangé, négatif = atténuation) ; plusieurs canaux peuvent partager la même commande.",
    ),
    (
        "MuteSWSlewAlg",
        "Rôle : coupe (mute) ou rétablit le signal avec un lissage logiciel : le son s'éteint ou revient en fondu, sans claquement.\nEntrées : Input.\nSorties : Mute Output (signal coupé ou laissé passer).\nRéglages : Mute (activé / désactivé).",
    ),
    (
        "MuteNoSlewAlg",
        "Rôle : coupe (mute) ou rétablit le signal instantanément, sans fondu.\nEntrées : Input.\nSorties : Mute Output.\nRéglages : Mute (activé / désactivé) ; peut s'appliquer à plusieurs canaux avec une seule case.",
    ),
    (
        "EQ1940Invert",
        "Rôle : inverse la polarité du signal (multiplication par -1) quand l'inversion est activée ; utile pour corriger une enceinte ou un micro câblé à l'envers.\nEntrées : Mono Input.\nSorties : Inverted Mono Output.\nRéglages : Invert (activé / désactivé).",
    ),
    // EQ
    (
        "EQ1940Single",
        "Rôle : filtre du second ordre (biquad) paramétrable : cloche (peaking), plateau (shelf), passe-bas, passe-haut, passe-bande ou coupe-bande (notch). Version double précision : moins de bruit de quantification, surtout utile pour les filtres à basse fréquence.\nEntrées : Filter In.\nSorties : Filter Out.\nRéglages : un filtre par bande (le nombre de bandes est réglable) : type de filtre, fréquence, gain en dB et Q selon le type.",
    ),
    (
        "EQ1940SingleS",
        "Rôle : filtre du second ordre (biquad) paramétrable : cloche (peaking), plateau (shelf), passe-bas, passe-haut, passe-bande ou coupe-bande (notch). Version simple précision : la double précision a moins de bruit de quantification, surtout pour les filtres à basse fréquence.\nEntrées : Filter In.\nSorties : Filter Out.\nRéglages : un filtre par bande (le nombre de bandes est réglable) : type de filtre, fréquence, gain en dB et Q selon le type.",
    ),
    // Crossovers
    (
        "CrossoverFilter2WayAlgSP",
        "Rôle : filtre de répartition (crossover) 2 voies qui sépare le signal en bande grave (low) et bande aiguë (high), par exemple vers un woofer et un tweeter. Version simple précision.\nEntrées : Input Signal.\nSorties : Low Pass Out (grave) et High Pass Out (aigu).\nRéglages : pour chaque limite de bande, type de filtre (Linkwitz-Riley, Butterworth ou Bessel) et fréquence de coupure ; inversion de polarité de la bande grave.",
    ),
    (
        "CrossoverFilter2WayAlgDP",
        "Rôle : filtre de répartition (crossover) 2 voies qui sépare le signal en bande grave (low) et bande aiguë (high), par exemple vers un woofer et un tweeter. Version double précision.\nEntrées : Input Signal.\nSorties : Low Pass Out (grave) et High Pass Out (aigu).\nRéglages : pour chaque limite de bande, type de filtre (Linkwitz-Riley, Butterworth ou Bessel) et fréquence de coupure ; inversion de polarité de la bande grave.",
    ),
    (
        "CrossoverFilter3WayAlgSP",
        "Rôle : filtre de répartition (crossover) 3 voies (grave / médium / aigu), par exemple pour un système woofer + médium + tweeter. Version simple précision.\nEntrées : Input Signal.\nSorties : Low Pass Out (grave), Mid-Band Out (médium) et High Pass Out (aigu).\nRéglages : type de filtre et fréquence pour chaque limite de bande ; inversion de polarité des bandes grave et aiguë.",
    ),
    // Mixers
    (
        "StereoMixerAlg",
        "Rôle : mélange plusieurs entrées stéréo en une seule sortie stéréo, chaque entrée ayant son propre gain.\nEntrées : paires stéréo Left Mix In / Right Mix In (le nombre de paires est réglable).\nSorties : Left Mixed Out et Right Mixed Out.\nRéglages : un gain par paire d'entrées (-30 à +6 dB ; 0 dB = niveau inchangé).",
    ),
    (
        "MultCtrlMixer1940Alg",
        "Rôle : mélange plusieurs entrées mono en une seule sortie, chaque entrée ayant son propre gain.\nEntrées : Mix In (répétable ; le nombre d'entrées est réglable).\nSorties : Mixed Output.\nRéglages : un gain par entrée (-30 à +6 dB).",
    ),
    (
        "NxNMixer1940Alg",
        "Rôle : mélangeur matriciel N×M : chaque sortie est un mélange de toutes les entrées, chaque point de croisement (crosspoint) ayant son propre gain.\nEntrées : les N entrées du mélange (dimensions réglables).\nSorties : les M sorties (dimensions réglables).\nRéglages : un gain par point de croisement entrée×sortie (-30 à +6 dB) ; mettez le gain à zéro pour retirer une contribution.",
    ),
    // Routing: mux, demux, crossfade
    (
        "StMuxSwSlew",
        "Rôle : commutateur (mux) stéréo : choisit l'une des paires d'entrées stéréo et la route vers la sortie, avec fondu enchaîné (crossfade) au changement pour éviter les clics.\nEntrées : paires stéréo Left Input / Right Input (nombre réglable).\nSorties : Left Out et Right Out.\nRéglages : Select (index de l'entrée choisie, de 0 à N-1).",
    ),
    (
        "IndexDemuxAlg",
        "Rôle : démultiplexeur (demux) mono : envoie l'entrée vers une seule des sorties, choisie par la broche Index Output Select ; les sorties non choisies restent à 0.\nEntrées : Index Output Select (numéro de la sortie à activer) et Mono Input (signal à router).\nSorties : De-Mux Output (plusieurs sorties, une seule active).\nRéglages : aucun paramètre ; tout se fait par la broche Index Output Select.",
    ),
    (
        "XFadeAlg",
        "Rôle : fondu enchaîné (crossfade) entre deux entrées, piloté de l'extérieur par la broche Source Select (0 = entrée 1, valeur maximale = entrée 2).\nEntrées : Source Select (position du fondu) et deux entrées Input.\nSorties : Output (mélange des deux entrées).\nRéglages : Step (index 1–23) qui règle la vitesse du fondu.",
    ),
    (
        "DCinputmuxAlgSlew",
        "Rôle : multiplexeur indexé (mux) mono avec lissage logiciel : sélectionne une entrée parmi plusieurs et bascule vers elle en fondu, sans clic.\nEntrées : Source Select (numéro de l'entrée choisie) et plusieurs entrées Mono Input (nombre réglable).\nSorties : Mono Output.\nRéglages : SW Slew Rate (6–22) qui règle la vitesse du fondu.",
    ),
    // Delays
    (
        "MultCtrlDelGrowAlg",
        "Rôle : retarde le signal d'un nombre entier d'échantillons (ligne de retard), par exemple pour aligner des enceintes ou créer un écho.\nEntrées : Input Signal.\nSorties : Delayed Signal (signal retardé).\nRéglages : Delay (nombre d'échantillons) ; Max delay (structurel, fixé à la compilation) réserve la mémoire de la ligne de retard — l'ADAU1701 dispose de 2048 mots de données au total, à partager entre tous les retards.",
    ),
    (
        "MultCtrlFracDelGrowFixedAlg",
        "Rôle : retarde le signal d'un nombre fractionnaire d'échantillons (valeur interpolée), pour un alignement temporel fin entre haut-parleurs (décalage inférieur à un échantillon).\nEntrées : Input Signal.\nSorties : Delayed Signal.\nRéglages : Delay (en échantillons fractionnaires) ; Max delay (structurel) réserve la mémoire nécessaire.",
    ),
    // Compressors / limiter
    (
        "StdRMSCompressorAlg_2ndGen",
        "Rôle : compresseur RMS stéréo standard : au-dessus du seuil (threshold), il réduit le niveau selon le ratio, avec knee, attaque, maintien (hold) et relâchement (release). Utile pour réduire la dynamique ou protéger un système.\nEntrées : Left In et Right In (signal stéréo).\nSorties : Compressed Left Out et Compressed Right Out.\nRéglages : courbe de gain (seuil, ratio, knee, dessinée dans l'éditeur de courbe), Attack (ms), Hold (ms), Release (ms) et Input Gain (dB, gain d'entrée avant détection).",
    ),
    (
        "StdRMSCompressorExtDetAlg_SecondGen",
        "Rôle : compresseur RMS stéréo standard dont le niveau est mesuré sur une entrée de détection externe (sidechain) au lieu du signal lui-même : par exemple pour faire « pomper » la musique sur une voix.\nEntrées : Left In et Right In (audio à compresser) et Ext Detect (signal de détection).\nSorties : Compressed Left Out et Compressed Right Out.\nRéglages : courbe de gain (seuil, ratio, knee), Attack (ms), Hold (ms), Release (ms) et Input Gain (dB).",
    ),
    (
        "limiterAlg",
        "Rôle : limiteur RMS : au-dessus du seuil (threshold), le niveau RMS est ramené le long d'une courbe de limitation fixe, puis relâché au taux de décroissance (decay) ; empêche le signal de dépasser un plafond.\nEntrées : Input Signal.\nSorties : Output Signal (limité), Limiter Ratio (rapport de limitation courant) et Limiter Active Flag (indicateur d'activité).\nRéglages : Threshold (dB), RMS TC (constante de temps RMS, en dB/s) et Decay (5–23). Pour une limitation en crête (peak), utilisez plutôt un compresseur Peak avec une courbe de limitation.",
    ),
    // Signal generators
    (
        "sin_lookupAlg1940",
        "Rôle : générateur de tonalité sinusoïdale (table de correspondance), par exemple pour un signal de test.\nEntrées : aucune (générateur autonome).\nSorties : Sine Signal.\nRéglages : Frequency (Hz) et On (0/1 pour l'activer).",
    ),
    (
        "SquareAlg",
        "Rôle : oscillateur à onde carrée.\nEntrées : aucune.\nSorties : Square Signal.\nRéglages : Frequency (Hz) et On (0/1).",
    ),
    (
        "WhiteNAlgNew",
        "Rôle : générateur de bruit blanc (toutes les fréquences à niveau égal), utile pour tester un filtre ou mesurer une réponse.\nEntrées : aucune.\nSorties : White Noise Signal.\nRéglages : On (0/1 pour l'activer).",
    ),
    (
        "LinearSweepAlg",
        "Rôle : balayage fréquentiel linéaire (sweep) de Start à Stop par pas égaux, en tonalité continue (tonalité fixe si Start = Stop) ; utile pour mesurer la réponse d'un système.\nEntrées : aucune.\nSorties : Linear Sweep Signal.\nRéglages : Start, Stop, Cycles per step (cycles par pas), Steps (nombre de pas) et On (0/1).",
    ),
    (
        "LogSweepAlg",
        "Rôle : balayage fréquentiel logarithmique (sweep log) de Start à Stop, en tonalité continue (tonalité fixe si Start = Stop) ; utile pour mesurer la réponse d'un système.\nEntrées : aucune.\nSorties : Log Sweep Signal.\nRéglages : Start, Stop, Cycles per step (cycles par pas), Steps (nombre de pas) et On (0/1).",
    ),
    // Sum, split, logic switch
    (
        "AdderAlg",
        "Rôle : additionne (mélange) plusieurs signaux en un seul, sans réglage de gain.\nEntrées : Add In (répétable ; ajoutez autant d'entrées que nécessaire).\nSorties : Sum Result (somme des entrées).\nRéglages : aucun.",
    ),
    (
        "MultiCtrlSplitter",
        "Rôle : répartiteur (splitter) qui envoie une même entrée vers plusieurs sorties, chacune avec son propre gain (par exemple vers plusieurs enceintes ou traitements).\nEntrées : Splitter Input.\nSorties : Split Out (répétable ; nombre de sorties réglable).\nRéglages : un gain par sortie (-36 à +6 dB).",
    ),
    (
        "SwitchAlg",
        "Rôle : génère une commande tout-ou-rien : 1.0 (On) ou 0 (Off) au format 5.23, par exemple pour activer ou désactiver d'autres cellules.\nEntrées : aucune.\nSorties : Switch Signal.\nRéglages : On/Off (0 ou 1).",
    ),
    // First-order filter, DC source
    (
        "FistOrderSingle",
        "Rôle : filtre du premier ordre (6 dB/octave), réglable en passe-bas, passe-haut, plateau (shelf) ou passe-tout.\nEntrées : Filter In.\nSorties : Filter Out.\nRéglages : Type (passe-bas / passe-haut / plateau / passe-tout), Frequency (Hz), Gain (dB) et Enable ; le nombre de canaux (filtres) est réglable.",
    ),
    (
        "DCInpAlg",
        "Rôle : fournit une valeur constante (DC) : signal de commande fixe, décalage (offset) ou niveau lu par d'autres cellules.\nEntrées : aucune.\nSorties : DC Signal.\nRéglages : DC Value au format 5.23 (1.0 = pleine échelle numérique).",
    ),
];
