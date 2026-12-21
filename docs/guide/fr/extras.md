# Extras {#extras}

maxicom marche de la même façon avec tous les appareils, et ses propres fichiers
ne nomment ni carte ni fabricant. Pour quelques cartes courantes, nous proposons
des fichiers en plus, à part : des profils et des scripts. Ils ne sont pas
installés avec maxicom. Vous prenez ceux que vous voulez dans le [dossier
`extras`](https://github.com/Pierre-Mollard/maxicom/tree/main/extras) de son
dépôt.

| Extra | Pour |
| --- | --- |
| [`profiles/esp32.toml`](#esp32) | Les cartes ESP32 : couleurs des logs, touches de reset et de bootloader, notifications de crash |
| [`profiles/arduino.toml`](#arduino) | Les cartes Arduino : le format du serial plotter |
| [`scripts/esp32-flash.sh`](#flashing-an-esp32) | Flasher un ESP32 pendant que maxicom reste ouvert |
| [`scripts/with-port.sh`](#lending-the-port-to-a-command) | Lancer n'importe quelle commande qui a besoin du port série pendant que maxicom reste ouvert |
| [`scripts/decode-backtrace.sh`](#decoding-a-crash) | Montrer la fonction, le fichier et la ligne derrière les adresses d'un crash |
| [`scripts/uboot-load.sh`](#loading-a-file-through-u-boot) | Charger un fichier dans la mémoire d'une carte avec U-Boot, sans réseau |

Ce sont de simples fichiers texte : lisez-les, modifiez-les, ou copiez-en un
pour faire le vôtre.

## Installer un profil {#installing-a-profile}

Copiez le fichier dans le dossier `profiles`, à côté de `config.toml`. Sous
Linux, pour le profil `esp32` :

```bash
cd ~/.config/maxicom/profiles
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/profiles/esp32.toml
```

Sous macOS et Windows, le dossier est ailleurs, voir [Où sont ses
fichiers](install.md#where-its-files-are). Le popup des profils (`Ctrl-a P`)
montre aussi son chemin, et `c` le copie.

Donnez ensuite le profil à un lien, dans `links.toml` :

```toml
[[link]]
name = "board"
address = "/dev/ttyUSB0"
profiles = ["esp32"]
```

Ou essayez-le une fois avec `maxicom /dev/ttyUSB0 --profile esp32`. Voir
[Profils](profiles.md) pour tout ce qu'un profil peut faire.

maxicom ne change jamais un profil de votre dossier. Pour avoir une version plus
récente, copiez à nouveau le fichier.

## Les profils {#the-profiles}

### esp32 {#esp32}

Pour les cartes ESP32 avec un firmware ESP-IDF.

| Partie | Effet |
| --- | --- |
| Couleurs des logs | Colore chaque ligne selon son niveau : `E` rouge, `W` jaune, `I` bleu, `D` et `V` atténués |
| `Ctrl-a h` | Redémarre la carte avec RTS |
| `Ctrl-a H` | Lance le bootloader, prêt à flasher |
| `usb-bootloader` | Une commande qui lance le bootloader des puces avec un port USB natif |
| Triggers de crash | Une notification à chaque crash, et la marque `c` sur sa ligne : un panic, `abort()`, un dépassement de pile, le task watchdog, un brownout |
| Au chargement | Passe en mode ligne |
| À l'ouverture | Rien. Décommentez `on_open` dans le fichier pour redémarrer la carte à chaque ouverture du lien |

Les commandes de reset pilotent RTS et DTR : laissez donc le contrôle de flux
désactivé sur le lien. Elles conviennent au circuit d'auto-reset habituel : si
celui de votre carte est différent, changez les séquences dans le fichier.

### arduino {#arduino}

Pour les sketches qui affichent des nombres avec `Serial.print`.

| Partie | Effet |
| --- | --- |
| `serial-plotter` | Une [courbe](plots.md) qui lit `temp:23.4,hum:51` ou des nombres seuls, comme le serial plotter de l'IDE Arduino |
| Au chargement | Passe en mode ligne |

## Les scripts {#the-scripts}

### Flasher un ESP32 {#flashing-an-esp32}

Un seul programme à la fois peut utiliser un port série : maxicom doit donc le
lâcher pendant que vous flashez. `esp32-flash.sh` s'en occupe :

1. maxicom se détache du port.
2. `idf.py` flashe la carte.
3. maxicom se rattache, même si le flash a échoué ou si vous l'avez arrêté avec
   Ctrl-C.
4. Si le flash a réussi, la carte redémarre, et vous voyez tout son log de boot.

Un popup « Flashing » s'affiche dans maxicom jusqu'à la fin du script.

Il tourne avec bash, sous Linux et macOS. Téléchargez-le une fois et rendez-le
exécutable :

```bash
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/scripts/esp32-flash.sh
chmod +x esp32-flash.sh
```

Le script pilote maxicom avec son [API](api.md), qui doit être activée et avoir
le droit de toucher l'appareil. Dans `config.toml` :

```toml
[api]
enabled = true
device = "on"
```

Ensuite, avec maxicom ouvert sur la carte, et ESP-IDF chargé dans un autre
terminal :

```bash
./esp32-flash.sh                          # runs idf.py flash
./esp32-flash.sh -p /dev/ttyUSB1 flash    # runs idf.py with your arguments
```

Sans `-p` ni la variable `ESPPORT`, `idf.py` cherche une carte lui-même. Donnez
l'un des deux quand plusieurs cartes sont branchées.

### Prêter le port à une commande {#lending-the-port-to-a-command}

`with-port.sh` fait la même chose pour n'importe quelle carte et n'importe quel
outil. Donnez-lui le texte à afficher dans maxicom, puis la commande à lancer :

```bash
./with-port.sh "Flashing" make upload
```

maxicom se détache, la commande tourne, puis maxicom se rattache, même si la
commande a échoué ou si vous l'avez arrêtée avec Ctrl-C. Le popup avec votre
texte s'affiche jusqu'à la fin du script.

Le script se termine avec le code de sortie de la commande, ou 1 si la commande a
réussi mais que maxicom n'a pas pu reprendre le port. Il ne redémarre pas la
carte : ajoutez-le après, pour quand la commande a réussi :

```bash
./with-port.sh "Flashing" make upload && maxicom cli -q board-reset
```

`board-reset` envoie une impulsion sur DTR, ce qui redémarre la plupart des
cartes. Vous pouvez [la changer](keybindings.md) pour la vôtre.

Il demande un maxicom plus récent que 0.1.9. Téléchargez-le de la même façon, avec les mêmes réglages `[api]` que
ci-dessus :

```bash
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/scripts/with-port.sh
chmod +x with-port.sh
```

### Décoder un crash {#decoding-a-crash}

Quand un firmware plante, il n'affiche souvent que des adresses, comme
`0x400dde20`. `decode-backtrace.sh` retrouve le code derrière elles. Donnez-lui le
fichier ELF produit par votre build, et laissez-le ouvert dans un terminal à côté
de maxicom :

```bash
./decode-backtrace.sh build/firmware.elf
```

```text
0x400dde20: app_main at /home/me/firmware/main/main.c:25
0x400d73de: main_task at /home/me/esp-idf/components/freertos/app_startup.c:154
```

Il commence par ce que maxicom a déjà reçu : vous pouvez donc le lancer après le
crash. Il suit ensuite la carte jusqu'à ce que vous appuyiez sur Ctrl-C.

- Le fichier ELF doit être celui du firmware présent sur la carte, compilé avec
  les infos de debug (`-g`). Avec un autre build, les lignes affichées sont fausses.
- Il regarde toutes les adresses que la carte affiche, `0x` et 8 chiffres hexa, et
  laisse de côté celles qui ne sont pas du code.
- Il a besoin d'`addr2line`, du paquet `binutils`. Si le vôtre ne sait pas lire le
  fichier, nommez celui de votre toolchain :
  `ADDR2LINE=arm-none-eabi-addr2line ./decode-backtrace.sh build/firmware.elf`.

Il ne fait que lire : `enabled = true` dans `[api]` suffit. Pour le télécharger :

```bash
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/scripts/decode-backtrace.sh
chmod +x decode-backtrace.sh
```

### Charger un fichier avec U-Boot {#loading-a-file-through-u-boot}

Quand une carte n'a pas de réseau, ou que sa flash est abîmée, U-Boot peut encore
recevoir un fichier par le port série. `uboot-load.sh` fait tout l'échange :

```bash
./uboot-load.sh kernel.itb                        # loads it, stays in U-Boot
./uboot-load.sh kernel.itb 'bootm ${loadaddr}'    # then boots it
```

1. Il attend le prompt d'U-Boot, une minute au plus. Redémarrez la carte, sauf si
   elle est déjà au prompt : le script arrête l'autoboot.
2. Il lance le `loady` d'U-Boot et [envoie](file-transfers.md) le fichier. maxicom
   montre la progression.
3. Il vérifie qu'U-Boot a reçu tout le fichier.
4. Il lance votre commande U-Boot, si vous en avez donné une.

Le fichier va dans la mémoire de la carte, au `${loadaddr}` d'U-Boot. Rien n'est
écrit dans la flash, sauf si votre commande le fait. Gardez les guillemets simples
autour de la commande, sinon votre shell remplace `${loadaddr}` lui-même. Le
script envoie la commande sans attendre son résultat : regardez-le dans maxicom.

Un port série est lent : à 115200 bauds, comptez environ une minute et demie par
mégaoctet.

Il demande un maxicom plus récent que 0.1.9, `loady` dans votre U-Boot, et les
mêmes réglages `[api]` que pour [flasher un ESP32](#flashing-an-esp32). Si le
prompt de votre U-Boot n'est pas `=> `, changez-le en haut du script.

```bash
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/scripts/uboot-load.sh
chmod +x uboot-load.sh
```

### Écrire le vôtre {#writing-your-own}

Ces scripts sont courts et commentés, pour servir de modèles. Pour flasher
une autre carte avec un seul script, copiez `esp32-flash.sh` et changez deux
étapes : la commande qui flashe, et celle qui redémarre la carte. [Depuis le shell](api.md#from-the-shell-maxicom-cli) liste ce
que `maxicom cli` sait faire, et [Scripts](scripting.md) va plus loin.

## En proposer un {#proposing-one}

Votre carte n'est pas là ? Son profil pourrait aider d'autres personnes :
[CONTRIBUTING.md](https://github.com/Pierre-Mollard/maxicom/blob/main/CONTRIBUTING.md#extras)
dit ce qui fait un bon extra.
