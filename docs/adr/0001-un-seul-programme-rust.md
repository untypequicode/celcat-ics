# Un seul programme Rust sert le site et l'API

Le site était rendu par un serveur Node (Nuxt), à côté de l'API en Rust. Astro produit désormais des fichiers statiques, que le programme Rust charge en mémoire au démarrage et sert lui-même : une seule image sans shell ni Node, et plus aucune dépendance npm en production. En échange, ce qui dépend de l'hébergeur (adresse du site, Umami, codes de vérification) ne peut plus être calculé à chaque requête : le programme l'écrit dans les pages au démarrage, et en déduit la Content-Security-Policy.
