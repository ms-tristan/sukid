# Sukid — Journal des décisions de design

> Registre des choix faits pour le jeu. Il fait foi en cas de doute.
> - **Validé** : décidé, s'impose au code et aux documents.
> - **Proposition** : rédigé dans les documents (souvent une addition de rédaction), à confirmer.
> - **Ouvert** : à trancher.

## Validé

### Monde et histoire
- La surface est invivable : désert, villes détruites et pauvres, chaleur extrême — même un robot ne peut pas y vivre. *(Document d'origine)*
- Le gouvernement a créé une ville moderne, protégée de la misère. *(Document d'origine)*
- Les humains ont créé des robots ; les premiers prototypes ont échappé à leur contrôle et vivent leur vie : ce sont les joueurs. *(Document d'origine)*
- L'intelligence des prototypes est inégalable et ne peut pas être refaite ; les humains veulent les récupérer. *(Document d'origine)*
- Les humains ont créé une armée de « robots zombies » pour chercher les prototypes. *(Document d'origine)*
- Les robots zombies sont d'un style futuriste et effrayant (effet cyberpsychose de *Cyberpunk*). *(Document d'origine)*
- Le robot joueur vit dans les sous-sols, dans une station de métro ; il apprend qu'il est recherché et se déplace de station en station pour survivre. *(Document d'origine)*
- Les robots zombies peuvent venir de n'importe où, pas seulement de la surface. *(Précision)*
- Le style graphique actuel (DA ancienne, jeu d'horreur, PS2 / lithographie) est parfait et ne change pas. *(Décision)*

### Jeu et joueur
- Solo ou multijoueur, pas de maximum de nombre de joueurs. *(Document d'origine)*
- Le robot a une batterie qui se vide au fil du temps, plus ou moins selon les actions. *(Document d'origine)*
- Le robot est fait de 6 membres modifiables (tête, bras droit, bras gauche, corps, jambe droite, jambe gauche) : skins et personnalisation avec des items trouvés. *(Document d'origine)*
- Inventaire : 5 items maximum sur le robot. *(Document d'origine)*

### Équipe et train
- **Un seul train par équipe.** *(Précision)*
- Le train a un système de vie : il peut être endommagé. *(Document d'origine)*
- Le train a un moteur électrique à batterie : il faut parfois le charger. *(Document d'origine)*
- Le train, vide au départ, se modifie et s'améliore au gré de chaque équipe. *(Document d'origine)*
- Le train est la maison des robots : le robot y est rattaché et peut y recharger ses batteries. *(Document d'origine)*
- Le marchand est intégré dans le train (achat d'items). *(Document d'origine)*

### Marchand et monnaies
- Le marchand apparaît après chaque fin de station, lors du déplacement vers la station suivante. *(Document d'origine)*
- Il vend des items, plus ou moins chers selon leur utilité. *(Document d'origine)*
- Composants électroniques (principalement en tuant des mobs) → améliorer le robot, l'armer, améliorer et modifier le train. *(Document d'origine)*
- Jetons de casino (beaucoup plus rares) → skins du robot, un par membre (6). *(Document d'origine)*

### Robots zombies
- 4 types : Basique (lent, peu de dégâts, premiers mobs), Distance (armes à distance), Gros (très lent, beaucoup de dégâts), Rapide (petit, rapide, dégâts moyens). *(Document d'origine)*
- Au fil de la partie, les dégâts et la vie augmentent et des variantes apparaissent. *(Document d'origine)*
- Leur but : trouver les membres de l'équipe et les tuer. *(Document d'origine)*
- Ils peuvent endommager le train. *(Document d'origine)*

### Stations
- Toutes les stations respectent les règles obligatoires, **sauf les deux premières (l'intro)**. *(Document d'origine + précision)*
- Les missions sont propres à chaque station et relèvent de la conception : elles ne sont pas des règles. *(Précision)*

### Exemples de missions (idées, pas des règles)
- Sortir brièvement à la surface pour activer un mécanisme. *(Exemple donné)*
- Aller à pied jusqu'à la station suivante pour permettre au train de quitter la station actuelle. *(Exemple donné)*

## Proposition (à confirmer)

Tout ce qui, dans [Histoire et lore](Histoire_et_lore.md) et [Règles et détails](Regles_et_details.md), n'est pas listé ci-dessus sous « Validé » est une **proposition de rédaction**. En particulier :

- Les 10 règles des stations (bonnes pour l'utilisateur, à figer mot pour mot).
- Les listes « Ce qu'on doit y trouver, ce qu'on peut y faire » (obligatoire / fréquent / parfois / jamais).
- Les exemples de missions au-delà des deux validés.
- L'intégration du **Listener** comme variante d'élite des robots zombies.
- L'être-à-terre, le relevé par un équipier et le retour dans le train sans ce qu'on portait.
- Les détails de la Cité, du vieux métro, des lignes et des origines des monnaies.
- Les précisions du marchand : prix qui montent avec la profondeur, liste des marchandises, packs de batterie, renforts de coque.
- Les règles de batterie (extinction à zéro, recharge par un équipier, packs), de dégâts du train (réparation au marchand ou en station) et d'améliorations du train.

## Ouvert

### Histoire et lore
- Que signifie le nom **Sukid** ? (Idée : le nom de la Cité des humains.)
- Quelle est la cause de la surface invivable ?
- Y a-t-il un objectif final, ou seulement tenir ?
- Pourquoi l'intelligence des prototypes ne peut-elle pas être refaite ?
- Qui est le marchand ?
- Plusieurs équipes peuvent-elles se croiser dans un même réseau ? Se battent-elles ?
- Qui a fabriqué les prototypes, et que racontent exactement les traces du dépôt (dessin, traits comptés, tombe, croix rouge) ?

### Règles et valeurs
- Contenu exact des deux premières stations (l'intro).
- Que se passe-t-il quand le train est détruit ?
- Où trouve-t-on précisément les jetons de casino ?
- Comment équilibrer le solo ?
- **Toutes les valeurs chiffrées** : PV et dégâts des 4 types de robots zombies, scaling par station, drain de batterie du robot et du train, capacités, prix du marchand, butins, nombre de mobs par horde, portées, cadences.
- Multijoueur « sans maximum » face à la limite serveur actuelle (32 par défaut).
