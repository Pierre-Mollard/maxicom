# Introduction {#introduction}

<p align="center">
  <img src="../images/maxicom-logo.svg" alt="maxicom" width="336">
</p>

maxicom est un terminal série pour la console, dans l'esprit de minicom. Il
ouvre un port série, ou un appareil joignable en TCP, affiche ce que l'appareil
envoie, et lui envoie ce que vous tapez. Il tourne sous Linux, macOS et Windows.

En plus de l'essentiel, il vous donne :

- deux vues des mêmes données, un terminal et un lecteur de logs ligne par
  ligne ;
- un scrollback avec copie et recherche ;
- des enregistrements, et une sauvegarde de chaque session, qui revient au
  lancement suivant ;
- un panneau qui montre les octets bruts et, en mode terminal, un dump hexa
  relié à l'écran : sélectionnez du texte et ses octets s'allument ;
- des courbes en direct des nombres que votre appareil affiche ;
- une ligne de commande, et des triggers qui répondent aux prompts de boot à
  votre place ;
- une barre d'état que vous pouvez réécrire ;
- une [API](api.md), désactivée par défaut, pour vos scripts et pour les agents
  IA avec [`maxicom mcp`](mcp.md), selon les permissions que vous donnez.

maxicom n'est lié à aucune carte. Pour quelques cartes courantes, des profils et
des scripts tout prêts sont proposés à part, à ajouter si vous le voulez : voir
[Extras](extras.md).

<p align="center">
  <img class="on-light" src="../images/looks-day.gif" loading="lazy" width="100%" alt="maxicom sur le shell d'une carte, un style après l'autre : thèmes chauds, froids, pastel, phosphore et clairs, barres d'état avec flèches Powerline, dégradés et onglets, avec et sans bordures, chacun avec son nom et son réglage en dessous">
  <img class="on-dark" src="../images/looks-night.gif" loading="lazy" width="100%" alt="maxicom sur le shell d'une carte, un style après l'autre : thèmes chauds, froids, pastel, phosphore et clairs, barres d'état avec flèches Powerline, dégradés et onglets, avec et sans bordures, chacun avec son nom et son réglage en dessous">
</p>

Chaque style ci-dessus tient en quelques lignes de [`theme.toml`](theme.md) et
de [`config.toml`](settings.md) : les couleurs, les bordures, et une [barre
d'état](status-bar.md) que vous écrivez vous-même. `Ctrl-a r` les recharge sans
redémarrer.

maxicom démarre sans bordures, comme minicom : le texte de votre appareil
remplit la fenêtre, avec une barre d'état en dessous. Dans ce guide, les
captures d'écran du mode ligne ont les bordures, car les cadres séparent bien la
zone de saisie du log. Deux réglages donnent ce style, voir
[Bordures](settings.md#borders).

## Deux modes {#two-modes}

Tout ce que l'appareil envoie alimente deux vues. `Ctrl-a m` passe de l'une à
l'autre.

**Le mode terminal** est le mode par défaut. C'est un émulateur de terminal :
les couleurs, les mouvements du curseur et les programmes plein écran (vim, top,
menuconfig) marchent comme dans un terminal local. Chaque touche part vers
l'appareil dès que vous la tapez, et Enter envoie CR. Utilisez-le pour un shell
sur l'appareil. Voir [Mode terminal](terminal-mode.md).

**Le mode ligne** est un lecteur de logs avec une zone de saisie. Le texte reçu
est découpé en lignes, avec au choix des timestamps, le retour à la ligne et
plusieurs modes d'affichage (texte, brut, hexa...). Vous écrivez une ligne dans
la zone de saisie et Enter l'envoie. Utilisez-le pour les logs et les commandes
de type AT. Voir [Mode ligne](line-mode.md).

`mode`, dans `config.toml`, choisit le mode au démarrage (`"terminal"` ou
`"line"`).

Les deux vues sont tenues à jour en permanence : quand vous changez de mode,
vous retrouvez tout l'historique dans l'autre. C'est le réglage
`dual_mode_buffering = "always_both"`. Sur un lien très rapide, `"active_only"`
n'alimente que le mode affiché, ce qui demande moins de travail.

Pour n'utiliser qu'un seul mode, mettez l'autre dans `disabled_mode` (`"line"`
ou `"terminal"`). Essayer d'y passer affiche alors un simple avertissement, et
ce mode ne reçoit plus rien. `mode` ne peut pas être le mode désactivé.

## L'écran {#the-screen}

| Partie | Ce qu'elle montre |
| --- | --- |
| Historique | La sortie de l'appareil, dans le mode en cours. La barre d'état dit lequel : `LINE` ou `TERM`. |
| Zone de saisie | En mode ligne seulement : la ligne que vous écrivez. |
| Barre d'état | En bas : le mode, le lien et ses réglages, ce qui tourne (un enregistrement, un envoi de fichier, des triggers armés), la position du défilement, les compteurs RX / TX, l'heure, et `?` / `≡` pour l'aide et les réglages. La plupart de ses blocs réagissent au clic. Voir [Barre d'état](status-bar.md). |
| Panneau des octets bruts | Caché par défaut (`Ctrl-a B`) : les octets tels qu'ils arrivent, en hexa, octal ou binaire. Voir [Panneau des octets bruts](raw-side-panel.md). |
| Notifications | De courts messages en haut à droite. Voir [Notifications](notifications.md). |

Ce guide appelle **la vue** la partie de l'historique que vous voyez. Monter et
descendre dans la vue, c'est **défiler** ; la déplacer sur le côté, quand des
lignes sont plus larges qu'elle, c'est le **pan**.

### Effacer l'écran {#clearing-the-screen}

| Touche | Effet |
| --- | --- |
| `Ctrl-a c` | Efface la vue. Ce qui s'y trouvait monte dans l'historique : il suffit de remonter pour le revoir. |
| `Ctrl-a C` | Efface aussi l'historique : tout ce qui a été reçu disparaît de la vue et du scrollback |

Les deux agissent sur le mode en cours ; l'autre mode garde son historique.
Aucune ne touche à la [sauvegarde de session](capture.md#session-backup) ni à un
enregistrement.

## Le préfixe {#the-prefix}

Ce que vous tapez part vers l'appareil. Les touches de maxicom viennent après un
préfixe, `Ctrl-a` : appuyez sur `Ctrl-a`, relâchez, puis appuyez sur la touche.
Par exemple, `Ctrl-a z` ouvre l'aide.

- `Ctrl-a Ctrl-a` envoie un vrai `Ctrl-a` à l'appareil.
- Quelques touches marchent sans le préfixe : `Ctrl-q` quitte, `Shift-PageUp`
  fait défiler.
- Toutes les touches peuvent être changées, le préfixe aussi. Voir [Raccourcis
  clavier](keybindings.md).

## Comment les touches sont écrites {#how-keys-are-written}

Ce guide écrit les touches comme maxicom les affiche :

- Une lettre est écrite comme vous la tapez : `c` et `C` (Shift-c) sont donc
  deux touches différentes.
- `Ctrl-a` est le préfixe, et `Ctrl-C` serait Ctrl-Shift-c.
- `Shift-` n'est écrit que pour les touches qui n'ont pas de majuscule :
  `Shift-Tab`, `Shift-Right`, `Shift-PageUp`.

## S'y retrouver {#finding-your-way}

| Pour | Appuyez sur |
| --- | --- |
| Voir toutes les touches, par section, et les commandes | `Ctrl-a z` |
| Changer les réglages courants, chacun avec sa touche | `Ctrl-a o` (ou `Ctrl-a s`) |
| Atteindre les actions principales à la souris | Un clic droit |
| Lancer une commande, avec complétion | `Ctrl-a :`, la [ligne de commande](command-line.md) |

![Le popup d'aide sur les touches à préfixe, un onglet par section](../images/help.png)

Vous découvrez maxicom ? Commencez par l'[Installation](install.md), puis la
[Prise en main](quick-start.md). Vous connaissez minicom ? Lisez [Venir de
minicom](coming-from-minicom.md).
