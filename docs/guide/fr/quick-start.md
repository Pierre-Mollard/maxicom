# Prise en main {#quick-start}

Un tour des dix choses que vous ferez le plus, avec une carte branchée en USB.

## 1. Ouvrir le port {#1-open-the-port}

```bash
maxicom /dev/ttyUSB0             # COM3 sous Windows
maxicom /dev/ttyUSB0 -b 921600   # un autre baud rate
```

Par défaut, c'est 115200 8N1. Si vous ne donnez pas de port, maxicom s'ouvre sur
le répertoire : choisissez un port avec les flèches et appuyez sur Enter. S'il
n'y a aucun port, il s'ouvre sur un popup « No device », où `j` liste vos
sessions passées.

## 2. Taper {#2-type}

Vous démarrez en mode terminal : vos touches partent vers l'appareil, comme dans
n'importe quel terminal. La barre d'état montre le mode (`TERM`), le port, le
baud rate et les compteurs RX / TX.

## 3. Passer en mode ligne {#3-switch-to-line-mode}

Appuyez sur `Ctrl-a m`. La sortie s'affiche maintenant en lignes, avec une zone
de saisie en bas. Tapez une ligne et appuyez sur Enter pour l'envoyer, suivie de
LF (`tx_eol` change cela). Haut et Bas parcourent les lignes déjà envoyées.
`Ctrl-a m` à nouveau revient au mode terminal.

## 4. Remonter dans l'historique {#4-scroll-back}

Utilisez la molette ou `Shift-PageUp`. Les nouvelles données ne déplacent pas
une vue que vous avez fait défiler. `Shift-End`, ou taper du texte, vous ramène
à la sortie en direct.

## 5. Copier {#5-copy}

Faites glisser la souris : le texte est copié quand vous relâchez le bouton.

Ou appuyez sur `Ctrl-a [` pour le mode copie : déplacez-vous avec les flèches ou
`h j k l`, appuyez sur `v` pour commencer une sélection, `y` pour la copier, Esc
pour sortir.

Un clic droit là où vous tapez colle la copie. Voir [Mode copie et
souris](copy-mode-and-mouse.md).

## 6. Chercher {#6-search}

Appuyez sur `Ctrl-a ?` et tapez : les résultats s'allument, le plus récent
d'abord. Ctrl-n et Ctrl-p sautent de l'un à l'autre. Enter vous laisse en mode
copie sur le résultat, où `n` et `N` continuent d'un résultat à l'autre.
`Ctrl-a /` cherche à partir de la ligne la plus ancienne.

## 7. Enregistrer {#7-record}

Appuyez sur `Ctrl-a l`, puis sur Enter pour lancer un enregistrement sous le nom
proposé. `● REC` apparaît dans la barre d'état ; `Ctrl-a l` à nouveau l'arrête.

Vous n'avez pas besoin d'y penser : chaque session est aussi sauvegardée toute
seule, et revient au lancement suivant sur le même port. Voir
[Capture](capture.md).

## 8. Redémarrer la carte {#8-reset-the-board}

`Ctrl-a h` donne une impulsion sur DTR, ce qui redémarre la plupart des cartes.
`Ctrl-a f` envoie un break.

## 9. Enregistrer le lien {#9-save-the-link}

Appuyez sur `Ctrl-a d` pour ouvrir le répertoire, puis sur `s` pour enregistrer
sous un nom le port en cours et ses réglages. La prochaine fois,
`maxicom <name>` l'ouvre. Voir [Liens enregistrés](saved-links.md).

## 10. Quitter {#10-quit}

Appuyez sur `Ctrl-a q` (ou `Ctrl-q`), puis `y`. Appuyer deux fois sur `Ctrl-q`
quitte aussi. Depuis un popup, le premier appui le ferme : trois appuis quittent
maxicom de n'importe où.

## Perdu ? {#lost}

`Ctrl-a z` liste toutes les touches, et un clic droit ouvre un menu des actions
principales.

## Et ensuite {#next-steps}

| Si | Lisez |
| --- | --- |
| Le texte s'affiche mal : lignes en escalier, lignes écrites les unes sur les autres, caractères bizarres | [Encodage et fins de ligne](encoding-and-newlines.md) |
| Un shell sur l'appareil revient à la ligne au mauvais endroit, ou vim se dessine à la mauvaise taille | [Shells série](terminal-mode.md#serial-shells) |
| Vous voulez une touche pour mettre un ESP32 dans son bootloader, ou pour arrêter l'autoboot de U-Boot | [Profils](profiles.md#the-profiles-that-come-with-maxicom), [Ligne de commande](command-line.md) et [Triggers](triggers.md) |
| Votre appareil affiche des nombres que vous voulez voir en courbe | [Courbes](plots.md) |
| Vous voulez d'autres touches, couleurs ou barre d'état | [Raccourcis clavier](keybindings.md), [Thème](theme.md), [Barre d'état](status-bar.md) |
