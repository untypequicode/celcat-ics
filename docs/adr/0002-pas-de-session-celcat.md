# Pas de session Celcat, même chiffrée

La version 1 acceptait un cookie de session Celcat, en clair puis dans un jeton chiffré, pour lire les emplois du temps non publics. Nous l'avons retiré : une session expire, donc l'abonnement finissait toujours par casser, alors que cette option imposait un secret à garder pour toujours, des emplois du temps privés sur le disque et des liens à ne jamais partager. Les anciens liens de ce type reçoivent une erreur 410 : l'agenda garde ce qu'il a déjà, au lieu de se vider.
