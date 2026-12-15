# JuiceMarket

Mod pour **VODKA 0.7.3** (GTA VI, version Series X 1.0.2.1), en mode histoire hors ligne.
JuiceMarket est une appli de téléphone pour acheter des véhicules, des maisons, des
garages et des entreprises. Elle permet aussi de **louer et revendre tes maisons**,
le tout **en français** et avec une interface façon menus de GTA V, à l'ambiance GTA VI.

> JuiceMarket est basé sur **[PandaMart](https://github.com/Leering/PandaMart)** de Leering
> (licence MIT), lui-même construit sur **VODKA** de skuza (licence GPL-3.0). Merci à eux.
> Le but est de remplacer petit à petit leur code par le nôtre.

**Ce dépôt ne contient aucun fichier du jeu**, ni code, ni assets, ni sauvegardes. Il faut
ta propre copie du jeu et VODKA.

## Ce que JuiceMarket ajoute

- **Location des maisons** : sur la page d'une maison que tu possèdes, « Mettre en location ».
  Elle rapporte un loyer chaque jour de jeu (par défaut 1 % de son prix), jusqu'à 2 jours
  d'attente. Va devant la porte et maintiens **Y** pour récupérer le loyer. Tant qu'elle est
  louée, on ne peut plus y entrer. « Reprendre » la rend habitable.
- **Revente** : « Vendre » rend 70 % du prix. La maison redevient achetable.
- **Interface** : accueil en grille de 6 cases, listes avec photos, fiches avec un gros bouton,
  barre de touches, style coucher de soleil + néon.
- **Français** : l'appli, les maisons, garages, équipements, entreprises, messages d'argent et le
  fichier de réglages (le reste est en cours).
- **Réglages** dans `juicemarket.ini` : prix, loyers (section `[rentals]`), durée d'attente du
  loyer, pourcentage de revente.

## Installation

1. Ferme le jeu et garde une copie de tes sauvegardes.
2. Télécharge `juicemarket.dll` et `juicemarket.ini` depuis la page **Releases**, et mets-les dans
   un dossier `mods` à côté de `vodka.exe`.
3. Les photos du catalogue viennent de PandaMart : télécharge `PandaMart-v4.zip` depuis
   [ses releases](https://github.com/Leering/PandaMart/releases) et copie son dossier
   `mods\catalog` dans ton dossier `mods`.
4. Dans le lanceur VODKA, onglet **Mods**, active les mods natifs.
5. En jeu, ouvre le téléphone et choisis **JuiceMarket**.

Pour désinstaller, retire `juicemarket.dll`. Les sauvegardes du jeu ne sont jamais modifiées :
l'état du mod est rangé à côté, dans `phonemod-saves`.

## Compiler

Le `.dll` se compile pour Windows, depuis Windows ou par compilation croisée depuis Linux :

```sh
cargo install cargo-xwin
cargo xwin build -p phonemod --release --target x86_64-pc-windows-msvc
# -> target/x86_64-pc-windows-msvc/release/juicemarket.dll
```

Tests des calculs (loyer, revente, réglages, navigation), sur n'importe quel système :

```sh
cargo test -p juicemarket-logic -p jm-host-tests
```

Le fichier `apps/larp/juicemarket.ini` se régénère avec
`JM_WRITE_INI=1 cargo test -p jm-host-tests write_ini`.

## Où est le code de JuiceMarket

- `crates/juicemarket-logic/` : les calculs et les règles (loyer, revente, sauvegarde, argent en
  français, navigation de l'appli), sans dépendance au jeu.
- `apps/larp/src/homerent.rs` : la location et la vente des maisons en jeu.
- `crates/larp-gpu/src/phonescreen/page.rs` : le dessin de l'appli (style, grille, fiche).
- `crates/larp-hle/src/settings/phoneapp.rs` : la navigation de l'appli.
- `crates/jm-host-tests/` : les tests du fichier de réglages, hors de Windows.

## Licences

L'ensemble est sous **GPL-3.0** (`LICENSE`), comme VODKA. Le code de PandaMart est sous MIT
(`LICENSE-PandaMart-MIT.txt`). Le README d'origine de VODKA est dans `docs/VODKA-README.md`.
