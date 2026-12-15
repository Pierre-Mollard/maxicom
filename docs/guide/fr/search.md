# Recherche {#search}

Une recherche trouve du texte ou des octets dans l'historique et y amène le
curseur du [mode copie](copy-mode-and-mouse.md#copy-mode). Elle marche dans les
deux modes.

![Une recherche de temp en mode ligne, ses résultats allumés, leur nombre dans la barre de recherche](../images/search.png)

## Lancer une recherche {#starting-a-search}

| Touche | Lance |
| --- | --- |
| `Ctrl-a /` | Une recherche vers l'avant, en descendant dans l'historique |
| `Ctrl-a ?` | Une recherche vers l'arrière, en remontant dans l'historique |
| `/` en mode copie | Une recherche vers l'avant, depuis le curseur |
| `?` en mode copie | Une recherche vers l'arrière, depuis le curseur |

Search, dans le menu du clic droit, fait la même chose que `Ctrl-a /`.

Une recherche se fait toujours en mode copie. `Ctrl-a /` et `Ctrl-a ?` entrent
d'abord en mode copie, en bas de la vue. Depuis la vue en direct, `Ctrl-a ?`
trouve le résultat le plus récent et `Ctrl-a /` le plus ancien.

La barre de recherche s'ouvre juste sous l'historique : dans sa bordure du bas
quand il n'y a rien d'autre dedans, sinon sur une ligne à elle, et l'historique
perd une ligne. En mode terminal, l'écran de l'appareil garde sa taille : c'est
la vue qui défile d'une ligne.

La barre montre la recherche comme vous la taperiez dans vi, `/` pour une
recherche vers l'avant et `?` vers l'arrière, avec à droite le nombre de
résultats et les touches :

```text
/error                                    (3/12)  n/N Match · Esc Exit
```

Une recherche d'octets affiche `[bytes]` avant le `/`. Au-delà de 1000
résultats, le nombre devient `1000+`. Pendant que vous tapez, la barre d'état
affiche `SRCH` ; une fois que Enter vous amène au résultat, elle revient à
`COPY`.

## Taper la recherche {#typing-the-search}

La barre s'ouvre vide, avec votre dernière recherche en gris. Enter sur la barre
vide la relance ; tapez pour chercher autre chose.

Tapez le texte : tous les résultats s'allument pendant que vous tapez, et le
résultat en cours ressort. Le curseur du mode copie suit le résultat en cours,
et la vue avec lui. La barre montre le numéro du résultat en cours et leur
nombre. Jusqu'à 1000 résultats sont trouvés.

Le premier résultat est celui qui suit le curseur pour une recherche vers
l'avant, et celui qui le précède vers l'arrière. S'il n'y en a pas de ce côté,
la recherche continue depuis l'autre bout de l'historique, et une notification
le dit quand vous appuyez sur Enter. Un résultat juste sous le curseur est
sauté.

| Touche | Effet |
| --- | --- |
| Ctrl-n / Ctrl-p | Résultat suivant / précédent, en descendant / remontant dans l'historique |
| Enter | Ferme la barre, le curseur sur le résultat en cours |
| Esc | Ferme la barre |
| Tab | Passe d'une recherche de texte à une recherche d'octets |
| Up / Down | Une recherche plus ancienne / plus récente à la place de votre texte, parmi celles qui commencent pareil |

Les 100 dernières recherches lancées avec Enter sont gardées, pour les deux
modes, jusqu'à ce que maxicom quitte.

Esc vous ramène à votre point de départ, et garde votre dernière recherche pour
`n` et `N` : ce que vous avez tapé est oublié. Une recherche lancée avec
`Ctrl-a /` ou `Ctrl-a ?` quitte le mode copie et revient à la vue en direct.
Lancée en mode copie, elle remet le curseur où il était, avec votre sélection.

## Parcourir les résultats {#going-through-the-matches}

Après Enter, vous restez en mode copie. Les résultats restent allumés et la
barre reste, avec la recherche, le résultat en cours et les touches pour les
parcourir. Ils disparaissent quand vous quittez le mode copie.

| Touche | Effet |
| --- | --- |
| `n` | Résultat suivant, dans le sens de la recherche |
| `N` | Résultat suivant, dans l'autre sens |
| `/` / `?` | Une nouvelle recherche vers l'avant / l'arrière depuis le curseur |
| `*` | Une recherche du mot sous le curseur |

`n` et `N` partent du curseur : ils marchent donc aussi après que vous l'avez
déplacé. Ils déplacent le curseur sans perdre une sélection : commencez-en une
avec `v`, puis `n` pour l'étendre jusqu'au résultat suivant. Après le dernier
résultat, on continue depuis l'autre bout de l'historique, et une notification
le dit.

En mode copie, `n` ramène aussi les résultats de votre dernière recherche, même
après avoir quitté le mode copie.

## Chercher le mot sous le curseur {#searching-the-word-under-the-cursor}

En mode copie, `*` cherche le mot sous le curseur, vers l'avant, comme si vous
l'aviez tapé puis validé avec Enter : le curseur va au résultat suivant, les
résultats restent allumés, `n` et `N` les parcourent, et le mot entre dans
l'historique des recherches. Le mot est celui qu'un double-clic sélectionne. Sur
un espace, c'est le mot suivant de la ligne ; s'il n'y en a pas après le
curseur, une notification le dit simplement.

Le mot est cherché comme du texte, pas comme un mot entier : `*` sur `err`
trouve aussi `error`. Pour une recherche vers l'arrière, mettez
`search-word-backward` sur une touche dans `[copy_mode]`, par exemple `#` ; il
n'a pas de touche par défaut.

## Recherche de texte {#text-search}

Une recherche de texte ignore la casse : `error` trouve `ERROR`, et `été` trouve
`ÉTÉ`.

Elle cherche dans ce qui est affiché : en mode ligne, les lignes dans leur mode
d'affichage en cours ; en mode terminal, l'écran et le scrollback, ou seulement
l'écran tant qu'une application plein écran tourne. En mode terminal, les
résultats suivent l'écran : quand l'appareil le redessine, les anciens
disparaissent et les nouveaux s'allument.

## Recherche d'octets {#byte-search}

Une recherche d'octets cherche dans les données reçues. Écrivez les octets comme
le [panneau des octets bruts](raw-side-panel.md) les montre :

| Vue du panneau | Exemples |
| --- | --- |
| hex (par défaut) | `0d0a`, `0d 0a`, `0x0d 0x0a`, `\x0d\x0a` |
| octal | `015 012` |
| binary | les bits de chaque octet |

En mode terminal, elle parcourt tous les octets reçus, pas l'écran, et déplace
le curseur du panneau des octets bruts. Voir [Copier et chercher des
octets](raw-side-panel.md#copying-and-searching-bytes).

## Depuis la ligne de commande {#from-the-command-line}

`search <text>` sur la [ligne de commande](command-line.md) lance une recherche
de ce texte vers l'avant, avec la barre ouverte. Mettez-la sur une touche pour
une recherche fréquente.

## Couleurs {#colors}

La section `[search]` de `theme.toml` : `search_match` pour les résultats,
`search_match_active` pour celui en cours, et `search_indicator` pour le badge
`SRCH` de la barre d'état.
