language-name = Deutsch
language-plural-one = i = 1 and v = 0
language-decimal = {","}
language-group = {"."}
language-group-from = 1000
language-percent = { $value } %
language-month =
    { $month ->
        [1] Jan.
        [2] Feb.
        [3] März
        [4] Apr.
        [5] Mai
        [6] Juni
        [7] Juli
        [8] Aug.
        [9] Sep.
        [10] Okt.
        [11] Nov.
       *[12] Dez.
    }
language-date = { $day-padded }.{ $month-padded }.{ $year }
language-time = { $hour }:{ $minute }
language-date-time = { $date }, { $time }
language-bytes =
    { $count ->
        [one] { $count } Byte
       *[other] { $count } Byte
    }
language-kilobytes = { $value } kB
language-megabytes = { $value } MB
language-gigabytes = { $value } GB

common-cancel = Abbrechen
common-close = Schließen
common-continue = Fortfahren
common-back = Zurück
common-retry = Erneut versuchen
common-reset = Zurücksetzen
common-more = Mehr
common-on = Ein
common-off = Aus

window-toolbar = Symbolleiste
window-minimize = Minimieren
window-maximize = Maximieren
window-restore = Wiederherstellen
window-close = Schließen

menu-file = Datei
menu-edit = Bearbeiten
menu-view = Ansicht
menu-go = Gehe zu
menu-window = Fenster
menu-help = Hilfe
menu-services = Dienste
menu-hide-app = Recto ausblenden
menu-hide-others = Andere ausblenden
menu-show-all = Alle einblenden
menu-minimize = Im Dock ablegen
menu-quit = Recto beenden

file-open = Öffnen …
file-open-recent = Zuletzt geöffnet
file-recent-empty = Keine Einträge
file-recent-clear = Liste leeren
file-new-window = Neues Fenster
file-show-in-folder = Im Ordner anzeigen
file-close-tab = Tab schließen
file-close-other-tabs = Andere Tabs schließen
file-close-window = Fenster schließen
file-reopen-tab = Geschlossenen Tab wieder öffnen
file-next-tab = Nächster Tab
file-previous-tab = Vorheriger Tab
file-tabs = Geöffnete Dokumente
file-save = Speichern
file-save-as = Speichern unter …
file-save-copy = Kopie speichern …
file-saved = Gespeichert
file-saved-as = Als „{ $name }“ gespeichert
file-edited = Bearbeitet
file-read-only = Schreibgeschützt
file-untitled = Unbenannt
file-copy-suffix = { $name } (Kopie)
file-kind-pdf = PDF-Dokumente
file-kind-image = Bilder
file-kind-all = Alle Dateien
file-recent-forget = Aus der Liste entfernen

welcome-title = PDF öffnen
welcome-hint = Datei hierher ziehen oder auswählen.
welcome-choose = Datei auswählen …
welcome-recent = Zuletzt geöffnet
welcome-drop = Zum Öffnen loslassen
welcome-drop-unsupported = Nur PDF-Dateien lassen sich öffnen

unsaved-title = Änderungen an „{ $name }“ speichern?
unsaved-title-several =
    { $count ->
        [one] Änderungen an { $count } Dokument speichern?
       *[other] Änderungen an { $count } Dokumenten speichern?
    }
unsaved-text = Ohne Speichern gehen die Änderungen verloren.
unsaved-save = Speichern
unsaved-save-all = Alle speichern
unsaved-discard = Nicht speichern

changed-title = „{ $name }“ wurde von einem anderen Programm geändert
changed-text = In diesem Fenster gibt es auch ungespeicherte Änderungen. Beim Neuladen gehen sie verloren.
changed-reload = Neu laden
changed-keep = Geöffnete Version behalten
changed-reloaded = Dokument neu geladen
changed-overwrite = Überschreiben
changed-save-text = Beim Überschreiben geht die andere Version verloren.
changed-missing-title = „{ $name }“ wurde verschoben oder gelöscht
changed-missing-text = Das Dokument bleibt geöffnet. Beim Speichern wird die Datei neu angelegt.

replace-title = „{ $name }“ ist schon vorhanden
replace-text = Beim Speichern wird die vorhandene Datei ersetzt.
replace-confirm = Ersetzen
recovered-hint = Recto wurde unerwartet beendet. Die nicht gespeicherten Änderungen sind wieder da.

sidebar-show = Seitenleiste einblenden
sidebar-hide = Seitenleiste ausblenden
sidebar-pages = Seiten
sidebar-contents = Inhalt
sidebar-contents-empty = Dieses Dokument hat kein Inhaltsverzeichnis.
sidebar-annotations = Anmerkungen
sidebar-expand = Ausklappen
sidebar-collapse = Einklappen

page-label = Seite { $number }
page-position = Seite { $number } von { $count }
page-position-short = { $number } von { $count }
page-position-named = { $name } ({ $number } von { $count })
page-count =
    { $count ->
        [one] { $count } Seite
       *[other] { $count } Seiten
    }
page-go-to = Gehe zu Seite …
page-number = Seitennummer
page-number-invalid = Bitte eine Zahl von 1 bis { $count } eingeben.
page-go = Anzeigen
page-next = Nächste Seite
page-previous = Vorherige Seite
page-first = Erste Seite
page-last = Letzte Seite
page-back = Vorherige Ansicht
page-forward = Nächste Ansicht
page-in-document = Position im Dokument

view-zoom = Zoom
view-zoom-in = Vergrößern
view-zoom-out = Verkleinern
view-fit-width = Seitenbreite
view-fit-page = Ganze Seite
view-actual-size = Originalgröße
view-layout = Seitenanordnung
view-single-page = Einzelne Seite
view-continuous = Fortlaufend
view-two-pages = Zwei Seiten
view-two-pages-cover = Zwei Seiten mit Deckblatt
view-rotate-right = Nach rechts drehen
view-rotate-left = Nach links drehen
view-dark-pages = Dunkle Seiten
view-full-screen = Vollbild
view-leave-full-screen = Vollbild beenden
view-presentation = Präsentation
view-end-presentation = Präsentation beenden
view-hide-controls = Bedienelemente ausblenden
view-show-controls = Bedienelemente einblenden
view-controls-hidden = { $key } blendet die Bedienelemente wieder ein
view-black-screen = Schwarzer Bildschirm

search-open = Suchen
search-field = Im Dokument suchen
search-close = Suche schließen
search-clear = Suchfeld leeren
search-position = { $number } von { $count }
search-count =
    { $count ->
        [one] { $count } Treffer
       *[other] { $count } Treffer
    }
search-count-limit = Mehr als { $count } Treffer
search-none = Keine Treffer
search-running = Suche läuft …
search-reading = { $number } von { $count } Seiten gelesen
search-similar = Ähnliche Schreibweise
search-next = Nächster Treffer
search-previous = Vorheriger Treffer
search-options = Suchoptionen
search-match-case = Groß-/Kleinschreibung beachten
search-whole-words = Ganze Wörter
search-no-text = Dieses Dokument enthält keinen durchsuchbaren Text. Wahrscheinlich ist es ein Scan.

text-copy = Kopieren
text-select-all = Alles auswählen
text-copied = Kopiert
text-search-selection = Ausgewählten Text suchen

link-title = Diese Webadresse öffnen?
link-hint = Die Adresse stammt aus dem Dokument. Nur öffnen, wenn sie vertrauenswürdig aussieht.
link-open = Im Browser öffnen
link-copy = Adresse kopieren
link-mail-title = An diese E-Mail-Adresse schreiben?
link-mail-open = E-Mail schreiben
link-to-page = Zu Seite { $number }
link-blocked = Dieser Link startet ein Programm oder öffnet eine andere Datei. Recto öffnet solche Links nicht.
link-broken = Dieser Link führt ins Leere. Sein Ziel fehlt im Dokument.

annotate-start = Anmerkungen hinzufügen
annotate-done = Fertig
annotate-tools = Werkzeuge für Anmerkungen
annotate-select = Auswählen
annotate-highlight = Hervorheben
annotate-underline = Unterstreichen
annotate-strike-out = Durchstreichen
annotate-squiggly = Wellenlinie
annotate-draw = Zeichnen
annotate-text = Text
annotate-note = Notiz
annotate-signature = Unterschrift
annotate-picture = Bild
annotate-color = Farbe
annotate-more-colors = Weitere Farben
annotate-thickness = Strichstärke
annotate-thin = Dünn
annotate-medium = Mittel
annotate-thick = Dick
annotate-opacity = Deckkraft
annotate-text-size = Schriftgröße
annotate-font = Schriftart
annotate-font-sans = Ohne Serifen
annotate-font-serif = Mit Serifen
annotate-font-mono = Schreibmaschine
annotate-alignment = Ausrichtung
annotate-align-left = Linksbündig
annotate-align-center = Zentriert
annotate-align-right = Rechtsbündig
annotate-smaller-text = Kleinere Schrift
annotate-larger-text = Größere Schrift
annotate-missing-characters = Diese Zeichen lassen sich hier nicht darstellen: { $characters }

edit-undo = Rückgängig
edit-redo = Wiederholen
edit-delete = Löschen
edit-refused-page = Diese Seite lässt sich nicht ändern.
edit-refused-annotation = Diese Anmerkung ist geschützt und lässt sich nicht ändern.
edit-cut = Ausschneiden
edit-paste = Einfügen

color-yellow = Gelb
color-green = Grün
color-blue = Blau
color-pink = Rosa
color-red = Rot
color-orange = Orange
color-purple = Violett
color-black = Schwarz
color-gray = Grau
color-white = Weiß

note-placeholder = Notiz schreiben
note-add = Notiz hinzufügen
note-edit = Notiz bearbeiten
note-show = Notiz anzeigen
note-empty = Kein Text
note-reply-by = Antwort von { $author }
note-by = { $author }, { $date }
note-author-unknown = Unbekannt

list-title = Anmerkungen
list-empty = Noch keine Anmerkungen
list-empty-hint = Hervorhebungen, Zeichnungen und Notizen erscheinen hier.
list-count =
    { $count ->
        [one] { $count } Anmerkung
       *[other] { $count } Anmerkungen
    }
list-highlight = Hervorhebung
list-underline = Unterstreichung
list-strike-out = Durchstreichung
list-squiggly = Wellenlinie
list-drawing = Zeichnung
list-text = Text
list-note = Notiz
list-picture = Bild
list-signature = Unterschrift
list-other = Andere Anmerkung
list-deleted =
    { $count ->
        [one] { $count } Anmerkung gelöscht
       *[other] { $count } Anmerkungen gelöscht
    }

signature-new = Neue Unterschrift
signature-draw = Zeichnen
signature-type = Eintippen
signature-picture = Bild
signature-draw-hint = Hier unterschreiben
signature-type-hint = Namen eingeben
signature-clear = Löschen
signature-place = Einfügen
signature-remember = Für das nächste Mal behalten
signature-forget = Unterschrift entfernen
signature-is-picture = Eingefügt wird nur ein Bild der Unterschrift, keine digitale Signatur.

picture-choose = Bild auswählen …
picture-too-large = Das Bild ist zu groß. Bitte ein kleineres auswählen.
picture-unreadable = Das Bild lässt sich nicht lesen. Unterstützt werden PNG- und JPEG-Dateien.

form-text-field = Textfeld
form-check-box = Kontrollkästchen
form-option = Optionsfeld
form-list = Liste
form-menu = Auswahlmenü
form-button = Schaltfläche
form-signature-field = Signaturfeld
form-unnamed-field = Feld ohne Namen
form-required = Pflichtfeld
form-required-missing =
    { $count ->
        [one] { $count } Pflichtfeld ist leer
       *[other] { $count } Pflichtfelder sind leer
    }
form-show-missing = Feld anzeigen
form-locked = Dieses Feld lässt sich nicht ändern.
form-length =
    { $count ->
        [one] Höchstens { $count } Zeichen
       *[other] Höchstens { $count } Zeichen
    }
form-choose = Auswählen
form-show-fields = Formularfelder hervorheben
form-reset = Formular zurücksetzen …
form-reset-title = Alle Eingaben in diesem Formular löschen?
form-reset-text = Die Felder erhalten wieder ihre ursprünglichen Werte.
form-unsupported-title = Dieses Formular lässt sich hier nicht ausfüllen
form-unsupported-text = Es verwendet das Format XFA, das Recto nicht unterstützt.
form-calculated = Berechnete Felder werden nicht aktualisiert. Bitte Summen selbst nachrechnen.
form-script-button = Diese Schaltfläche startet ein Skript. Recto führt keine Skripte aus.
form-signature-unsupported = Recto kann nicht digital signieren.
form-button-inactive = Schaltflächen in Formularen haben in Recto keine Funktion.

password-title = „{ $name }“ ist geschützt
password-text = Zum Öffnen ist das Passwort nötig.
password-field = Passwort
password-open = Öffnen
password-wrong = Falsches Passwort. Bitte Groß- und Kleinschreibung prüfen.
password-show = Passwort anzeigen
password-hide = Passwort verbergen

open-failed-title = „{ $name }“ lässt sich nicht öffnen
open-failed-damaged = Die Datei ist beschädigt. Eine neue Kopie kann helfen.
open-failed-not-pdf = Die Datei ist kein PDF.
open-failed-empty = Die Datei ist leer. Eine neue Kopie kann helfen.
open-failed-encryption = Die Datei ist auf eine Art verschlüsselt, die Recto nicht unterstützt.
open-failed-too-demanding = Die Datei braucht beim Öffnen zu viel Arbeitsspeicher oder Zeit.
open-failed-missing = Die Datei existiert nicht mehr oder wurde verschoben.
open-failed-permission = Die Berechtigung zum Lesen der Datei fehlt.
open-failed-other = Die Datei lässt sich nicht lesen: { $reason }
open-running = Wird geöffnet …

draw-failed-title = Diese Seite lässt sich nicht anzeigen
draw-failed-damaged = Die Seite ist beschädigt.
draw-failed-slow = Der Aufbau der Seite hat zu lange gedauert.
draw-failed-memory = Die Seite braucht zu viel Arbeitsspeicher.
draw-running = Seite wird gezeichnet …

start-failed-title = Recto kann kein Fenster öffnen
start-failed-drivers = Die Grafiktreiber dieses Computers fehlen vielleicht oder sind beschädigt.

save-failed-title = „{ $name }“ wurde nicht gespeichert
save-failed-read-only = Die Datei ist schreibgeschützt. Bitte unter einem anderen Namen speichern.
save-failed-folder = In diesem Ordner lassen sich keine Dateien anlegen. Bitte einen anderen auswählen.
save-failed-space = Der Speicherplatz reicht nicht aus. Bitte Platz schaffen oder einen anderen Speicherort auswählen.
save-failed-damaged = Die Datei ist zu stark beschädigt, um Änderungen darin zu speichern.
save-failed-encryption = Bei dieser Art der Verschlüsselung lassen sich keine Änderungen speichern.
save-failed-other = Die Datei lässt sich nicht schreiben: { $reason }

signed-title = Dieses Dokument ist digital signiert
signed-text = Durch das Speichern von Änderungen wird die Signatur ungültig. Mit einer Kopie bleibt das signierte Dokument unverändert.
signed-text-later-change = Die Signatur bleibt gültig, das Dokument gilt dann aber als nachträglich geändert. Mit einer Kopie bleibt das signierte Dokument unverändert.
restricted-hint = Änderungen an diesem Dokument sind vom Verfasser nicht vorgesehen. Sie sind trotzdem möglich.
signed-save-copy = Kopie speichern …
signed-save-anyway = Trotzdem speichern

print-open = Drucken …
print-start = Drucken
print-printer = Drucker
print-no-printer = Kein Drucker gefunden
print-copies = Kopien
print-pages = Seiten
print-all-pages = Alle Seiten
print-current-page = Aktuelle Seite
print-range = Seitenbereich
print-range-example = Zum Beispiel 1-5, 8
print-range-invalid = Bitte Seiten in der Form 1-5, 8 eingeben.
print-paper = Papierformat
print-orientation = Ausrichtung
print-portrait = Hochformat
print-landscape = Querformat
print-scale = Skalierung
print-fit-paper = An Papierformat anpassen
print-double-sided = Beidseitig
print-grayscale = Schwarz-Weiß
print-annotations = Anmerkungen drucken
print-progress = Seite { $number } von { $count } wird gedruckt
print-done = An den Drucker gesendet
print-failed = Drucken fehlgeschlagen: { $reason }
print-automatic = Automatisch
print-pages-all = Alle
print-pages-current = Aktuelle
print-pages-range = Bereich
print-borderless = Randlos
print-searching = Drucker werden gesucht …
print-connecting = Wird verbunden …
print-waiting = Warten auf den Druckdialog
print-restricted-hint = Das Drucken dieses Dokuments ist vom Verfasser nicht vorgesehen. Es ist trotzdem möglich.
print-unprotected-hint = Das Passwort schützt weder die gedruckten Seiten noch die Kopie, die der Druckdienst eine Zeit lang aufbewahrt.
print-saved-unprotected = Das Passwort schützt diese Datei nicht.
print-range-beyond =
    { $count ->
        [one] Das Dokument hat nur { $count } Seite.
       *[other] Das Dokument hat nur { $count } Seiten.
    }
print-sheet = Blatt { $number } von { $count }
print-previous-sheet = Vorheriges Blatt
print-next-sheet = Nächstes Blatt
print-fewer-copies = Weniger Kopien
print-more-copies = Mehr Kopien
print-smaller = Verkleinern
print-larger = Vergrößern
print-printer-paused = Der Drucker ist angehalten. Gedruckt wird erst, wenn er wieder läuft.
print-problem-no-service = Der Druckdienst dieses Computers läuft nicht.
print-problem-gone = Der Drucker ist nicht mehr verfügbar.
print-problem-refuses = Der Drucker nimmt zurzeit keine Dokumente an.
print-problem-sign-in = Der Drucker verlangt einen Benutzernamen und ein Passwort.
print-problem-format = Der Drucker kann diese Art von Dokument nicht drucken.
print-problem-connection = Die Verbindung zum Druckdienst ist abgebrochen.
print-problem-page = Seite { $number } lässt sich nicht darstellen.

settings-title = Einstellungen
settings-open = Einstellungen …
settings-general = Allgemein
settings-reading = Lesen
settings-language = Sprache
settings-language-system = Systemsprache
settings-appearance = Erscheinungsbild
settings-appearance-system = System
settings-appearance-light = Hell
settings-appearance-dark = Dunkel
settings-glass = Glaseffekt
settings-glass-clear = Klar
settings-glass-frosted = Matt
settings-reduce-motion = Bewegung reduzieren
settings-reduce-motion-hint = Ersetzt Bewegungen durch sanftes Überblenden.
settings-reopen = Letzte Dokumente wieder öffnen
settings-reopen-hint = Jedes Dokument öffnet sich an der zuletzt gelesenen Stelle.
settings-default-zoom = Zoom beim Öffnen
settings-default-layout = Seitenanordnung beim Öffnen
settings-dark-pages = Dunkle Seiten im Dunkelmodus
settings-author = Name in Anmerkungen
settings-recognition = Text in Bildern erkennen
settings-recognition-hint = Macht Scans und Handschrift durchsuchbar. Alles bleibt auf diesem Computer.
settings-recognition-forget = Erkannten Text löschen
settings-recognition-forgotten = Der erkannte Text wurde gelöscht, die Dokumente sind unverändert
settings-recognition-not-forgotten = Der erkannte Text wurde nicht gelöscht: { $reason }
settings-restore = Auf Standard zurücksetzen
settings-failed = Die Einstellungen wurden nicht gespeichert: { $reason }
settings-author-none = Kein Name

shortcuts-title = Tastenkürzel
shortcuts-files = Dateien und Fenster
shortcuts-reading = Lesen
shortcuts-search = Suchen
shortcuts-annotating = Anmerkungen

key-control = Strg
key-shift = Umschalt
key-alt = Alt
key-escape = Esc
key-enter = Eingabe
key-space = Leertaste
key-tab = Tab
key-delete = Entf
key-backspace = Rücktaste
key-home = Pos1
key-end = Ende
key-page-up = Bild auf
key-page-down = Bild ab

info-title = Dokumentinformationen
info-open = Dokumentinformationen …
info-file = Datei
info-folder = Ordner
info-size = Größe
info-page-size = Seitengröße
info-page-dimensions = { $width } × { $height } mm
info-document-title = Titel
info-author = Autor
info-subject = Thema
info-keywords = Stichwörter
info-created = Erstellt
info-modified = Geändert
info-program = Erstellt mit
info-producer = PDF erzeugt mit
info-version = PDF-Version
info-encryption = Verschlüsselung
info-encryption-none = Keine
info-encryption-password = Passwortgeschützt
info-signature = Digitale Signatur
info-signature-none = Keine
info-signature-present = Vorhanden
info-unknown = Keine Angabe

about-title = Über Recto
about-version = Version { $version }
about-tagline = Ein schneller PDF-Betrachter
about-license = Freie Software unter der GNU GPL 3 oder neuer, ohne Gewährleistung
about-components = Open-Source-Komponenten
about-source = Quellcode
about-report = Problem melden
about-translate = Beim Übersetzen helfen
about-copy-details = Versionsangaben kopieren
