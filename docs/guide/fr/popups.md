# Popups {#popups}

La plupart des outils de maxicom s'ouvrent dans un popup par-dessus
l'historique : l'aide, les réglages, le répertoire, les dialogues qui demandent
un nom ou un chemin. Ils ont tous les mêmes touches, décrites une seule fois
ici. Les autres chapitres ne listent que les touches ajoutées par un popup.

![Le popup des réglages : chaque réglage avec sa touche, sur deux colonnes](../images/settings-popup.png)

## Se déplacer {#moving-around}

| Touche | Effet |
| --- | --- |
| `Up` `k` / `Down` `j` | Monter / descendre |
| `Left` `h` / `Right` `l` | Changer une valeur, ou d'onglet |
| `Home` `g` / `End` `G` | Premier / dernier élément |
| `PageUp` `Ctrl-u` / `PageDown` `Ctrl-d` | Une page plus haut / plus bas |
| `Tab` `Space` `Ctrl-n` / `Shift-Tab` `Ctrl-p` | Champ, valeur ou onglet suivant / précédent |
| `Enter` | Appliquer, ouvrir, confirmer |
| `Esc` `q` | Fermer |

Ce sont les touches `[dialog]` de `keymap.toml` : vous pouvez les changer là.
Voir [Raccourcis clavier](keybindings.md#dialog).

## Champs de texte {#text-fields}

Dans un popup où vous tapez du texte (un nom, un chemin), seules Enter, Esc, Tab
et Shift-Tab gardent leur rôle. Les autres touches modifient le texte : `j` ou
`q` s'écrivent donc comme des lettres.

## Leurs propres touches {#keys-of-their-own}

Certains popups ajoutent des touches, ou donnent un autre sens à une touche :
dans la liste des triggers, Space active ou désactive un trigger au lieu de
passer au suivant. Chaque chapitre liste ces touches, sous « En plus des touches
des popups ».

## La souris {#the-mouse}

Un clic sélectionne une ligne, un champ, un onglet ou un bouton. Dans les listes
(le répertoire, les triggers), un clic sur la ligne déjà sélectionnée agit comme
Enter. Les champs dessinés avec des flèches changent de valeur quand vous
cliquez sur une flèche.

## Questions {#questions}

Quand maxicom pose une question oui / non (quitter, supprimer, restaurer une
session), Enter ou `y` répond oui, Esc ou `n` répond non.

Quand un programme connecté à l'API lance une commande dont le niveau d'accès
est `ask`, le popup de l'API montre le nom du programme et la commande. Enter ou
`y` la lance, `a` la lance et laisse passer sans question les prochaines
commandes du même type de ce programme, jusqu'à sa déconnexion, Esc ou `n` la
refuse. Ce popup attend que vous fermiez celui où vous êtes, et refuse tout seul
une fois `ask_timeout` écoulé. Un clic en dehors ne le ferme pas.

Les popups du lien (détaché, perdu ou pas encore choisi) ne le retiennent pas :
la question s'affiche à leur place, et ils reviennent une fois la réponse
donnée, sauf si la commande a ouvert le lien.

## Popups d'erreur {#error-popups}

Une erreur que vous devez lire, comme un fichier de configuration qui ne se
charge pas, s'ouvre dans un popup avec les détails. Esc ou Enter le ferme.

## Les popups {#the-popups}

| Popup | Touche | Chapitre |
| --- | --- | --- |
| Aide | `Ctrl-a z` | [Réglages](settings.md#help) |
| Réglages | `Ctrl-a o`, `Ctrl-a s` | [Réglages](settings.md#the-settings-popup) |
| Répertoire | `Ctrl-a d` | [Le répertoire](directory.md) |
| Formulaire d'un lien enregistré | `n`, `e` ou `s` dans le répertoire | [Liens enregistrés](saved-links.md#editing-in-the-app) |
| Réglages de ligne | `Ctrl-a p` | [Liens](links.md#line-settings) |
| Taille du terminal | `Ctrl-a W` | [Mode terminal](terminal-mode.md#setting-the-size-by-hand) |
| Enregistrement | `Ctrl-a l` | [Capture](capture.md#starting-a-recording) |
| Capture d'écran | `Ctrl-a k`, `Ctrl-a K` | [Capture](capture.md#screenshots) |
| Liste des sessions | `Ctrl-a j` | [Capture](capture.md#session-browser) |
| Triggers | `Ctrl-a T` | [Triggers](triggers.md#the-trigger-browser) |
| Profils | `Ctrl-a P` | [Profils](profiles.md#the-profiles-popup) |
| Marques | `Ctrl-a '` | [Marques](marks.md#the-marks-popup) |
| Notifications | `notifications` sur la ligne de commande | [Notifications](notifications.md#the-notifications-popup) |
| Clients de l'API | `clients` sur la ligne de commande, un clic sur `API n` dans la barre d'état | [API](api.md#the-clients-popup) |
| Ligne de commande | `Ctrl-a :` | [Ligne de commande](command-line.md) |
| Chargement | `p` sur un groupe dans la liste des sessions | [Capture](capture.md#while-it-loads) |
| Menu du clic droit | Un clic droit | [Mode copie et souris](copy-mode-and-mouse.md#right-click-menu) |
| Detached, Connection Lost, No device | Affiché par le lien | [Liens](links.md#the-links-popups) |
| API | Une commande d'un programme réglée sur `ask` | [Questions](#questions), [Réglages](settings.md#api) |
