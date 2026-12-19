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

### Écrire le vôtre {#writing-your-own}

Le script est court et commenté, pour servir de modèle. Pour une autre carte,
copiez-le et changez deux étapes : la commande qui flashe, et celle qui
redémarre la carte. [Depuis le shell](api.md#from-the-shell-maxicom-cli) liste ce
que `maxicom cli` sait faire, et [Scripts](scripting.md) va plus loin.

## En proposer un {#proposing-one}

Votre carte n'est pas là ? Son profil pourrait aider d'autres personnes :
[CONTRIBUTING.md](https://github.com/Pierre-Mollard/maxicom/blob/main/CONTRIBUTING.md#extras)
dit ce qui fait un bon extra.
