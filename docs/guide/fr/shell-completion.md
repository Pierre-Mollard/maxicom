# Complétion du shell {#shell-completion}

maxicom peut compléter ses options et leurs valeurs quand vous appuyez sur Tab
dans bash, zsh, fish et PowerShell. Il complète aussi vos propres noms : vos
liens enregistrés, les ports série, vos profils et vos courbes, et, pour
`maxicom cli`, les maxicom en cours et les commandes de la ligne de commande.

## Comment ça marche {#how-it-works}

Chaque shell reçoit un petit script de maxicom. À chaque Tab, le script lance
`maxicom` avec les mots déjà tapés, et maxicom répond avec ce qui convient. Le
script n'est donc jamais périmé : une nouvelle option, un nouveau lien ou un
nouveau profil se complète dès qu'il existe.

Répondre à un Tab ne fait que lire vos fichiers de configuration. Cela n'en
écrit aucun, n'ouvre aucun port et n'envoie rien à un maxicom en cours ; cela
prend quelques millisecondes.

`maxicom --completions <shell>` affiche le script, pour `bash`, `zsh`, `fish` ou
`powershell`.

## Mise en place {#setting-it-up}

Prenez la ligne de votre shell. Ouvrez ensuite un nouveau shell.

| Shell | Mise en place |
| --- | --- |
| bash | `eval "$(maxicom --completions bash)"` à la fin de `~/.bashrc` |
| zsh | `eval "$(maxicom --completions zsh)"` dans `~/.zshrc`, après `compinit` |
| fish | `maxicom --completions fish > ~/.config/fish/completions/maxicom.fish`, une seule fois |
| PowerShell | `maxicom --completions powershell \| Out-String \| Invoke-Expression` dans votre `$PROFILE` |

### Enregistrer le script dans un fichier {#saving-the-script-as-a-file}

À la place de la ligne `eval`, vous pouvez enregistrer le script là où le shell
le trouve tout seul. Il se charge alors au premier Tab. Réécrivez le fichier
après une mise à jour de maxicom, au cas où le script aurait changé.

| Shell | Fichier |
| --- | --- |
| bash | `~/.local/share/bash-completion/completions/maxicom`, avec le paquet bash-completion installé |
| zsh | `_maxicom` dans un dossier de `$fpath`, par exemple `~/.zfunc/_maxicom` avec `fpath=(~/.zfunc $fpath)` avant `compinit` |
| fish | `~/.config/fish/completions/maxicom.fish` |

```bash
maxicom --completions bash > ~/.local/share/bash-completion/completions/maxicom
```

### Depuis une archive ou un paquet {#from-an-archive-or-a-package}

Les [archives des releases](install.md#prebuilt-binaries) contiennent les
scripts dans un dossier `completions` : `maxicom.bash`, `_maxicom` pour zsh,
`maxicom.fish` et `maxicom.ps1`. Un gestionnaire de paquets qui les installe les
met là où le shell les trouve : vous n'avez rien à faire.

## Ce qui est complété {#what-it-completes}

| Vous tapez | Tab propose |
| --- | --- |
| `maxicom ` | Vos liens enregistrés pour cette machine, puis les ports série |
| `maxicom -` | Les options, avec leur rôle dans zsh, fish et PowerShell |
| `maxicom --parity ` | Les valeurs que l'option accepte : `none`, `even`, `odd` |
| `maxicom -b 11` | Les baud rates courants qui commencent ainsi : `115200` |
| `maxicom -D ` | Les ports série, jamais le nom d'un lien enregistré |
| `maxicom --profile ` | Les profils activés |
| `maxicom --plot ` | Les courbes de `plots.toml` |
| `maxicom -C ` | Les fichiers, comme le shell les liste |
| `maxicom cli ` | `list`, `events`, `rx`, puis les commandes et vos `[commands]` |
| `maxicom cli --instance ` | Les maxicom en cours, par pid, avec leur lien |
| `maxicom cli baud ` | Ce que la [ligne de commande](command-line.md) propose à cet endroit |
| `maxicom cli events ` | Les types d'événements pas encore donnés |

Une valeur collée à son option se complète aussi : `--parity=e` devient
`--parity=even`, et `--config=` liste les fichiers.

Quand vous donnez `--config` sur la ligne, les liens et les profils proposés
sont ceux de ce fichier de réglages.

## Différences entre les shells {#differences-between-the-shells}

bash ne montre que les valeurs. zsh, fish et PowerShell montrent aussi le rôle
de chaque option, et disent si un nom est un lien enregistré ou un port série.

Quand maxicom n'a rien à proposer, bash et PowerShell listent les fichiers,
comme pour n'importe quel programme. zsh et fish ne proposent rien.

Le script PowerShell demande PowerShell 5.1 ou plus récent.
