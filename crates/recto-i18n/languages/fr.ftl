language-name = Français
language-plural-one = i = 0,1
language-decimal = {","}
language-group = {"\u202F"}
language-group-from = 1000
language-percent = { $value } %
language-month =
    { $month ->
        [1] janv.
        [2] févr.
        [3] mars
        [4] avr.
        [5] mai
        [6] juin
        [7] juil.
        [8] août
        [9] sept.
        [10] oct.
        [11] nov.
       *[12] déc.
    }
language-date = { $day ->
        [1] 1er
       *[other] { $day }
    } { $month } { $year }
language-time = { $hour }:{ $minute }
language-date-time = { $date } à { $time }
language-bytes =
    { $count ->
        [one] { $count } octet
       *[other] { $count } octets
    }
language-kilobytes = { $value } ko
language-megabytes = { $value } Mo
language-gigabytes = { $value } Go

common-cancel = Annuler
common-close = Fermer
common-continue = Continuer
common-back = Retour
common-retry = Réessayer
common-reset = Réinitialiser
common-more = Plus
common-on = Activé
common-off = Désactivé

window-toolbar = Barre d’outils
window-minimize = Réduire
window-maximize = Agrandir
window-restore = Restaurer
window-close = Fermer

menu-file = Fichier
menu-edit = Édition
menu-view = Affichage
menu-go = Aller
menu-window = Fenêtre
menu-help = Aide
menu-services = Services
menu-hide-app = Masquer Recto
menu-hide-others = Masquer les autres
menu-show-all = Tout afficher
menu-minimize = Placer dans le Dock
menu-quit = Quitter Recto

file-open = Ouvrir…
file-open-recent = Documents récents
file-recent-empty = Aucun document récent
file-recent-clear = Effacer la liste
file-new-window = Nouvelle fenêtre
file-show-in-folder = Afficher dans le dossier
file-close-tab = Fermer l’onglet
file-close-other-tabs = Fermer les autres onglets
file-close-window = Fermer la fenêtre
file-reopen-tab = Rouvrir l’onglet fermé
file-next-tab = Onglet suivant
file-previous-tab = Onglet précédent
file-tabs = Documents ouverts
file-save = Enregistrer
file-save-as = Enregistrer sous…
file-save-copy = Enregistrer une copie…
file-saved = Enregistré
file-saved-as = Enregistré sous « { $name } »
file-edited = Modifié
file-read-only = Lecture seule
file-untitled = Sans titre
file-copy-suffix = { $name } (copie)
file-kind-pdf = Documents PDF
file-kind-image = Images
file-kind-all = Tous les fichiers
file-recent-forget = Retirer de la liste

welcome-title = Ouvrir un PDF
welcome-hint = Déposer un fichier ici ou en choisir un.
welcome-choose = Choisir un fichier…
welcome-recent = Ouverts récemment
welcome-drop = Relâcher pour ouvrir
welcome-drop-unsupported = Seuls les fichiers PDF peuvent être ouverts

unsaved-title = Enregistrer les modifications de « { $name } » ?
unsaved-title-several =
    { $count ->
        [one] Enregistrer les modifications de { $count } document ?
       *[other] Enregistrer les modifications de { $count } documents ?
    }
unsaved-text = Les modifications non enregistrées seront perdues.
unsaved-save = Enregistrer
unsaved-save-all = Tout enregistrer
unsaved-discard = Ne pas enregistrer

changed-title = « { $name } » a été modifié par un autre programme
changed-text = Cette fenêtre contient aussi des modifications non enregistrées. Elles seront perdues si le fichier est rechargé.
changed-reload = Recharger
changed-keep = Garder la version ouverte
changed-reloaded = Document rechargé
changed-overwrite = Remplacer
changed-save-text = Le remplacement supprime l’autre version.
changed-missing-title = « { $name } » a été déplacé ou supprimé
changed-missing-text = Le document reste ouvert. L’enregistrement recréera le fichier.

replace-title = « { $name } » existe déjà
replace-text = L’enregistrement remplace le fichier existant.
replace-confirm = Remplacer
recovered-hint = Recto s’est fermé de façon inattendue. Les modifications non enregistrées ont été récupérées.

sidebar-show = Afficher la barre latérale
sidebar-hide = Masquer la barre latérale
sidebar-pages = Pages
sidebar-contents = Sommaire
sidebar-contents-empty = Ce document n’a pas de sommaire.
sidebar-annotations = Annotations
sidebar-expand = Développer
sidebar-collapse = Réduire

page-label = Page { $number }
page-position = Page { $number } sur { $count }
page-position-short = { $number } sur { $count }
page-position-named = { $name } ({ $number } sur { $count })
page-count =
    { $count ->
        [one] { $count } page
       *[other] { $count } pages
    }
page-go-to = Aller à la page…
page-number = Numéro de page
page-number-invalid = Saisir un nombre de 1 à { $count }.
page-go = Aller
page-next = Page suivante
page-previous = Page précédente
page-first = Première page
page-last = Dernière page
page-back = Vue précédente
page-forward = Vue suivante
page-in-document = Position dans le document

view-zoom = Zoom
view-zoom-in = Zoom avant
view-zoom-out = Zoom arrière
view-fit-width = Pleine largeur
view-fit-page = Page entière
view-actual-size = Taille réelle
view-layout = Disposition des pages
view-single-page = Une seule page
view-continuous = Défilement continu
view-two-pages = Deux pages
view-two-pages-cover = Deux pages avec couverture
view-rotate-right = Pivoter à droite
view-rotate-left = Pivoter à gauche
view-dark-pages = Pages sombres
view-full-screen = Plein écran
view-leave-full-screen = Quitter le plein écran
view-presentation = Présentation
view-end-presentation = Quitter la présentation
view-hide-controls = Masquer les commandes
view-show-controls = Afficher les commandes
view-controls-hidden = { $key } réaffiche les commandes
view-black-screen = Écran noir

search-open = Rechercher
search-field = Rechercher dans le document
search-close = Fermer la recherche
search-clear = Effacer la recherche
search-position = { $number } sur { $count }
search-count =
    { $count ->
        [one] { $count } résultat
       *[other] { $count } résultats
    }
search-count-limit = Plus de { $count } résultats
search-none = Aucun résultat
search-running = Recherche en cours…
search-reading = Pages lues : { $number } sur { $count }
search-similar = Orthographe proche
search-next = Résultat suivant
search-previous = Résultat précédent
search-options = Options de recherche
search-match-case = Respecter la casse
search-whole-words = Mots entiers
search-no-text = Ce document ne contient pas de texte, la recherche est donc impossible. Il s’agit sans doute d’un document numérisé.

text-copy = Copier
text-select-all = Tout sélectionner
text-copied = Copié
text-search-selection = Rechercher la sélection

link-title = Ouvrir cette adresse web ?
link-hint = L’adresse provient du document. Ne l’ouvrir que si elle semble fiable.
link-open = Ouvrir dans le navigateur
link-copy = Copier l’adresse
link-mail-title = Écrire à cette adresse e-mail ?
link-mail-open = Écrire un e-mail
link-to-page = Aller à la page { $number }
link-blocked = Ce lien lance un programme ou ouvre un autre fichier. Recto n’ouvre pas ce type de lien.
link-broken = Ce lien ne mène nulle part. Sa cible est absente du document.

annotate-start = Annoter
annotate-done = Terminé
annotate-tools = Outils d’annotation
annotate-select = Sélectionner
annotate-highlight = Surligner
annotate-underline = Souligner
annotate-strike-out = Barrer
annotate-squiggly = Soulignement ondulé
annotate-draw = Dessiner
annotate-text = Texte
annotate-note = Note
annotate-signature = Signature
annotate-picture = Image
annotate-color = Couleur
annotate-more-colors = Autres couleurs
annotate-thickness = Épaisseur
annotate-thin = Fin
annotate-medium = Moyen
annotate-thick = Épais
annotate-opacity = Opacité
annotate-text-size = Taille du texte
annotate-font = Police
annotate-font-sans = Sans empattement
annotate-font-serif = Avec empattement
annotate-font-mono = Chasse fixe
annotate-alignment = Alignement
annotate-align-left = Aligner à gauche
annotate-align-center = Centrer
annotate-align-right = Aligner à droite
annotate-smaller-text = Texte plus petit
annotate-larger-text = Texte plus grand
annotate-missing-characters = Ces caractères ne peuvent pas être affichés ici : { $characters }

edit-undo = Annuler
edit-redo = Rétablir
edit-delete = Supprimer
edit-refused-page = Cette page ne peut pas être modifiée.
edit-refused-annotation = Cette annotation est protégée et ne peut pas être modifiée.
edit-cut = Couper
edit-paste = Coller

color-yellow = Jaune
color-green = Vert
color-blue = Bleu
color-pink = Rose
color-red = Rouge
color-orange = Orange
color-purple = Violet
color-black = Noir
color-gray = Gris
color-white = Blanc

note-placeholder = Écrire une note
note-add = Ajouter une note
note-edit = Modifier la note
note-show = Afficher la note
note-empty = Aucun texte
note-reply-by = Réponse de { $author }
note-by = { $author }, { $date }
note-author-unknown = Auteur inconnu

list-title = Annotations
list-empty = Aucune annotation
list-empty-hint = Les passages surlignés, les dessins et les notes apparaissent ici.
list-count =
    { $count ->
        [one] { $count } annotation
       *[other] { $count } annotations
    }
list-highlight = Surlignage
list-underline = Soulignement
list-strike-out = Texte barré
list-squiggly = Soulignement ondulé
list-drawing = Dessin
list-text = Texte
list-note = Note
list-picture = Image
list-signature = Signature
list-other = Autre annotation
list-deleted =
    { $count ->
        [one] { $count } annotation supprimée
       *[other] { $count } annotations supprimées
    }

signature-new = Nouvelle signature
signature-draw = Dessiner
signature-type = Saisir
signature-picture = Image
signature-draw-hint = Signer ici
signature-type-hint = Saisir le nom
signature-clear = Effacer
signature-place = Insérer
signature-remember = Conserver pour la prochaine fois
signature-forget = Supprimer la signature
signature-is-picture = Seule une image de la signature est ajoutée. Ce n’est pas une signature numérique.

picture-choose = Choisir une image…
picture-too-large = L’image est trop grande. En choisir une plus petite.
picture-unreadable = L’image est illisible. Les fichiers PNG et JPEG sont pris en charge.

form-text-field = Champ de texte
form-check-box = Case à cocher
form-option = Bouton radio
form-list = Liste
form-menu = Menu déroulant
form-button = Bouton
form-signature-field = Champ de signature
form-unnamed-field = Champ sans nom
form-required = Obligatoire
form-required-missing =
    { $count ->
        [one] { $count } champ obligatoire est vide
       *[other] { $count } champs obligatoires sont vides
    }
form-show-missing = Afficher le champ
form-locked = Ce champ n’est pas modifiable.
form-length =
    { $count ->
        [one] { $count } caractère maximum
       *[other] { $count } caractères maximum
    }
form-choose = Choisir
form-show-fields = Mettre en évidence les champs du formulaire
form-reset = Réinitialiser le formulaire…
form-reset-title = Effacer toutes les saisies de ce formulaire ?
form-reset-text = Les champs retrouveront leurs valeurs d’origine.
form-unsupported-title = Ce formulaire ne peut pas être rempli ici
form-unsupported-text = Il utilise XFA, un format que Recto ne prend pas en charge.
form-calculated = Les champs calculés ne sont pas mis à jour. Vérifier les totaux.
form-script-button = Ce bouton exécute un script. Recto n’exécute pas les scripts.
form-signature-unsupported = Recto ne permet pas de signer numériquement.
form-button-inactive = Les boutons des formulaires sont sans effet dans Recto.

password-title = « { $name } » est protégé
password-text = Le mot de passe est nécessaire pour ouvrir le document.
password-field = Mot de passe
password-open = Ouvrir
password-wrong = Mot de passe incorrect. Vérifier les majuscules et les minuscules.
password-show = Afficher le mot de passe
password-hide = Masquer le mot de passe

open-failed-title = Impossible d’ouvrir « { $name } »
open-failed-damaged = Le fichier est endommagé. Une nouvelle copie peut résoudre le problème.
open-failed-not-pdf = Le fichier n’est pas un PDF.
open-failed-empty = Le fichier est vide. Une nouvelle copie peut résoudre le problème.
open-failed-encryption = Le fichier utilise un type de chiffrement que Recto ne prend pas en charge.
open-failed-too-demanding = L’ouverture du fichier nécessite trop de mémoire ou de temps.
open-failed-missing = Le fichier n’existe plus ou a été déplacé.
open-failed-permission = Droits insuffisants pour lire ce fichier.
open-failed-other = Impossible de lire le fichier : { $reason }
open-running = Ouverture en cours…

draw-failed-title = Impossible d’afficher cette page
draw-failed-damaged = La page est endommagée.
draw-failed-slow = L’affichage de la page a pris trop de temps.
draw-failed-memory = La page nécessite trop de mémoire.
draw-running = Affichage de la page…

start-failed-title = Recto ne peut pas ouvrir de fenêtre
start-failed-drivers = Les pilotes graphiques de cet ordinateur sont peut-être absents ou endommagés.

save-failed-title = « { $name } » n’a pas été enregistré
save-failed-read-only = Le fichier est en lecture seule. L’enregistrer sous un autre nom.
save-failed-folder = Impossible de créer des fichiers dans ce dossier. En choisir un autre.
save-failed-space = L’espace disque est insuffisant. Libérer de l’espace ou choisir un autre emplacement.
save-failed-damaged = Le fichier est trop endommagé pour y enregistrer des modifications.
save-failed-encryption = Ce type de chiffrement ne permet pas d’enregistrer des modifications.
save-failed-other = Impossible d’écrire le fichier : { $reason }

signed-title = Ce document est signé numériquement
signed-text = L’enregistrement de modifications invalidera la signature. Une copie laisse le document signé intact.
signed-text-later-change = La signature reste valide, mais le document sera considéré comme modifié après la signature. Une copie laisse le document signé intact.
restricted-hint = L’auteur n’a pas prévu de modifications dans ce document. Elles restent possibles.
signed-save-copy = Enregistrer une copie…
signed-save-anyway = Enregistrer quand même

print-open = Imprimer…
print-start = Imprimer
print-printer = Imprimante
print-no-printer = Aucune imprimante trouvée
print-copies = Copies
print-pages = Pages
print-all-pages = Toutes les pages
print-current-page = Page actuelle
print-range = Plage de pages
print-range-example = Par exemple 1-5, 8
print-range-invalid = Saisir les pages sous la forme 1-5, 8.
print-paper = Format du papier
print-orientation = Orientation
print-portrait = Portrait
print-landscape = Paysage
print-scale = Échelle
print-fit-paper = Adapter au papier
print-double-sided = Recto verso
print-grayscale = Noir et blanc
print-annotations = Imprimer les annotations
print-progress = Impression de la page { $number } sur { $count }
print-done = Envoyé à l’imprimante
print-failed = L’impression a échoué : { $reason }
print-automatic = Automatique
print-pages-all = Toutes
print-pages-current = Actuelle
print-pages-range = Plage
print-borderless = Sans marges
print-searching = Recherche d’imprimantes…
print-connecting = Connexion…
print-waiting = En attente de la boîte de dialogue d’impression
print-restricted-hint = L’auteur n’a pas prévu l’impression de ce document. Elle reste possible.
print-unprotected-hint = Le mot de passe ne protège ni les pages imprimées ni la copie que le service d’impression conserve un certain temps.
print-saved-unprotected = Le mot de passe ne protège pas ce fichier.
print-range-beyond =
    { $count ->
        [one] Le document n’a que { $count } page.
       *[other] Le document n’a que { $count } pages.
    }
print-sheet = Feuille { $number } sur { $count }
print-previous-sheet = Feuille précédente
print-next-sheet = Feuille suivante
print-fewer-copies = Moins de copies
print-more-copies = Plus de copies
print-smaller = Réduire
print-larger = Agrandir
print-printer-paused = L’imprimante est en pause. L’impression commencera à la reprise.
print-problem-no-service = Le service d’impression de cet ordinateur n’est pas démarré.
print-problem-gone = L’imprimante n’est plus disponible.
print-problem-refuses = L’imprimante n’accepte aucun document pour le moment.
print-problem-sign-in = L’imprimante demande un nom d’utilisateur et un mot de passe.
print-problem-format = L’imprimante ne peut pas imprimer ce type de document.
print-problem-connection = La connexion au service d’impression a été perdue.
print-problem-page = La page { $number } ne peut pas être dessinée.

settings-title = Paramètres
settings-open = Paramètres…
settings-general = Général
settings-reading = Lecture
settings-language = Langue
settings-language-system = Langue du système
settings-appearance = Apparence
settings-appearance-system = Système
settings-appearance-light = Clair
settings-appearance-dark = Sombre
settings-glass = Effet de verre
settings-glass-clear = Transparent
settings-glass-frosted = Dépoli
settings-reduce-motion = Réduire les animations
settings-reduce-motion-hint = Remplace les mouvements par des fondus.
settings-reopen = Rouvrir les derniers documents
settings-reopen-hint = Chaque document s’ouvre là où la lecture s’est arrêtée.
settings-default-zoom = Zoom par défaut
settings-default-layout = Disposition par défaut
settings-dark-pages = Pages sombres en mode sombre
settings-author = Nom dans les annotations
settings-recognition = Reconnaître le texte des images
settings-recognition-hint = Permet de rechercher dans les documents numérisés et manuscrits. Tout reste sur cet ordinateur.
settings-recognition-forget = Supprimer le texte reconnu
settings-recognition-forgotten = Le texte reconnu a été supprimé, les documents restent inchangés
settings-recognition-not-forgotten = Le texte reconnu n’a pas été supprimé : { $reason }
settings-restore = Rétablir les valeurs par défaut
settings-failed = Les paramètres n’ont pas été enregistrés : { $reason }
settings-author-none = Aucun nom

shortcuts-title = Raccourcis clavier
shortcuts-files = Fichiers et fenêtres
shortcuts-reading = Lecture
shortcuts-search = Recherche
shortcuts-annotating = Annotations

key-control = Ctrl
key-shift = Maj
key-alt = Alt
key-escape = Échap
key-enter = Entrée
key-space = Espace
key-tab = Tab
key-delete = Suppr
key-backspace = Retour arrière
key-home = Début
key-end = Fin
key-page-up = Page préc.
key-page-down = Page suiv.

info-title = Informations sur le document
info-open = Informations sur le document…
info-file = Fichier
info-folder = Dossier
info-size = Taille
info-page-size = Format des pages
info-page-dimensions = { $width } × { $height } mm
info-document-title = Titre
info-author = Auteur
info-subject = Sujet
info-keywords = Mots-clés
info-created = Date de création
info-modified = Date de modification
info-program = Créé avec
info-producer = PDF produit par
info-version = Version PDF
info-encryption = Chiffrement
info-encryption-none = Aucun
info-encryption-password = Protégé par mot de passe
info-signature = Signature numérique
info-signature-none = Aucune
info-signature-present = Présente
info-unknown = Non renseigné

about-title = À propos de Recto
about-version = Version { $version }
about-tagline = Un lecteur PDF rapide
about-license = Logiciel libre sous licence GNU GPL 3 ou ultérieure, sans garantie
about-components = Composants open source
about-source = Code source
about-report = Signaler un problème
about-translate = Participer à la traduction
about-copy-details = Copier les informations de version
