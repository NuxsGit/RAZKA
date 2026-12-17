# AZKAR — canal expérimental portable

AZKAR est une variante de test de RAZKA. Les changements expérimentaux ne deviennent pas stables automatiquement : ils doivent être revus, testés puis intégrés séparément à RAZKA. Ce dépôt ne crée pas de branche permanente ni de publication automatiquement ; la branche de cette session est imposée par Arena.

## Construire (Windows x64)

Dans un checkout propre, avec les mêmes prérequis que la release RAZKA (Rust, MSVC, SDK/DXC, Node et pnpm) :

```powershell
.\scripts\build-release.ps1 -Azkar
```

Le ZIP `dist/azkar/azkar-win64.zip` et son `SHA256SUMS.txt` sont séparés des fichiers `dist/` de RAZKA stable. Aucun installeur n'est produit. `-SkipBuild` est réservé aux binaires portant déjà le bon build ID ; `-AllowDirty` est réservé aux essais locaux et ne garantit pas que l'identifiant décrit tous les changements.

Extrayez chaque version dans un **nouveau dossier**, distinct de RAZKA et du jeu. Conservez `azkar-portable.txt` à côté de `razka-launcher.exe` : ce marqueur active le mode portable AZKAR et désactive l'updater et le retour aux versions RAZKA, y compris côté backend. Ne copiez pas uniquement l'exécutable. Sans marqueur, le launcher se comporte comme RAZKA normal. Les réglages se trouvent dans le dossier portable ; pour une nouvelle configuration, les dossiers de données et de cache proposés sont également locaux. Les chemins choisis par l'utilisateur, les variables d'environnement et les imports peuvent néanmoins pointer vers des données partagées : vérifier les chemins et sauvegarder les parties avant les essais.

Il n'y a **pas de mise à jour en place** : télécharger un nouveau ZIP, contrôler son SHA-256 et l'extraire dans un dossier séparé. Installer les composants nécessaires depuis le launcher ou des sources officielles, comme pour RAZKA. Les sauvegardes, caches et mods ne sont pas migrés automatiquement.

## Passage vers RAZKA

Pour chaque essai : conserver le commit et les logs, comparer avec la même scène et configuration sur Windows/Radeon, vérifier les scripts Linux, puis proposer uniquement le changement validé dans une PR ciblée vers RAZKA. Ne pas importer automatiquement les changements expérimentaux. Aucun gain ni stabilité matérielle ne sont garantis avant ces tests.

Le workflow manuel **AZKAR experimental portable** produit aussi un artefact GitHub Actions à partir de la référence sélectionnée, conservé 14 jours. Il ne publie ni release ni tag et ne met pas à jour le canal stable. Sur GitHub, le déclenchement manuel nécessite que le workflow soit présent sur la branche par défaut ; le build du workflow est encore à valider.
