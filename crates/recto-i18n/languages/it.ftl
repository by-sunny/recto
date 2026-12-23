language-name = Italiano
language-plural-one = i = 1 and v = 0
language-decimal = {","}
language-group = {"."}
language-group-from = 10000
language-percent = { $value }%
language-month =
    { $month ->
        [1] gen
        [2] feb
        [3] mar
        [4] apr
        [5] mag
        [6] giu
        [7] lug
        [8] ago
        [9] set
        [10] ott
        [11] nov
       *[12] dic
    }
language-date = { $day } { $month } { $year }
language-time = { $hour }:{ $minute }
language-date-time = { $date }, { $time }
language-bytes =
    { $count ->
        [one] { $count } byte
       *[other] { $count } byte
    }
language-kilobytes = { $value } kB
language-megabytes = { $value } MB
language-gigabytes = { $value } GB

common-cancel = Annulla
common-close = Chiudi
common-continue = Continua
common-back = Indietro
common-retry = Riprova
common-reset = Reimposta
common-more = Altro
common-on = Attivato
common-off = Disattivato

window-toolbar = Barra degli strumenti
window-minimize = Riduci a icona
window-maximize = Massimizza
window-restore = Ripristina
window-close = Chiudi

menu-file = File
menu-edit = Modifica
menu-view = Vista
menu-go = Vai
menu-window = Finestra
menu-help = Aiuto
menu-services = Servizi
menu-hide-app = Nascondi Recto
menu-hide-others = Nascondi altre
menu-show-all = Mostra tutte
menu-minimize = Contrai
menu-quit = Esci da Recto

file-open = Apri…
file-open-recent = Apri recenti
file-recent-empty = Nessun documento recente
file-recent-clear = Svuota elenco
file-new-window = Nuova finestra
file-show-in-folder = Mostra nella cartella
file-close-tab = Chiudi scheda
file-close-other-tabs = Chiudi le altre schede
file-close-window = Chiudi finestra
file-reopen-tab = Riapri scheda chiusa
file-next-tab = Scheda successiva
file-previous-tab = Scheda precedente
file-tabs = Documenti aperti
file-save = Salva
file-save-as = Salva con nome…
file-save-copy = Salva una copia…
file-saved = Salvato
file-saved-as = Salvato come “{ $name }”
file-edited = Modificato
file-read-only = Sola lettura
file-untitled = Senza titolo
file-copy-suffix = { $name } (copia)
file-kind-pdf = Documenti PDF
file-kind-image = Immagini
file-kind-all = Tutti i file
file-recent-forget = Rimuovi dall’elenco

welcome-title = Apri un PDF
welcome-hint = Trascina qui un file o scegline uno.
welcome-choose = Scegli file…
welcome-recent = Aperti di recente
welcome-drop = Rilascia per aprire
welcome-drop-unsupported = Si possono aprire solo file PDF

unsaved-title = Salvare le modifiche a “{ $name }”?
unsaved-title-several =
    { $count ->
        [one] Salvare le modifiche a { $count } documento?
       *[other] Salvare le modifiche a { $count } documenti?
    }
unsaved-text = Se non vengono salvate, le modifiche andranno perse.
unsaved-save = Salva
unsaved-save-all = Salva tutto
unsaved-discard = Non salvare

changed-title = “{ $name }” è stato modificato da un altro programma
changed-text = In questa finestra ci sono anche modifiche non salvate. Ricaricando il file andranno perse.
changed-reload = Ricarica
changed-keep = Mantieni la versione aperta
changed-reloaded = Documento ricaricato
changed-overwrite = Sovrascrivi
changed-save-text = Sovrascrivendo si perde l’altra versione.
changed-missing-title = “{ $name }” è stato spostato o eliminato
changed-missing-text = Il documento resta aperto. Salvandolo, il file viene creato di nuovo.

replace-title = “{ $name }” esiste già
replace-text = Il salvataggio sostituisce il file esistente.
replace-confirm = Sostituisci
recovered-hint = Recto si è chiuso in modo imprevisto. Le modifiche non salvate sono state recuperate.

sidebar-show = Mostra barra laterale
sidebar-hide = Nascondi barra laterale
sidebar-pages = Pagine
sidebar-contents = Indice
sidebar-contents-empty = Questo documento non ha un indice.
sidebar-annotations = Annotazioni
sidebar-expand = Espandi
sidebar-collapse = Comprimi

page-label = Pagina { $number }
page-position = Pagina { $number } di { $count }
page-position-short = { $number } di { $count }
page-position-named = { $name } ({ $number } di { $count })
page-count =
    { $count ->
        [one] { $count } pagina
       *[other] { $count } pagine
    }
page-go-to = Vai alla pagina…
page-number = Numero di pagina
page-number-invalid = Inserire un numero da 1 a { $count }.
page-go = Vai
page-next = Pagina successiva
page-previous = Pagina precedente
page-first = Prima pagina
page-last = Ultima pagina
page-back = Vista precedente
page-forward = Vista successiva
page-in-document = Posizione nel documento

view-zoom = Zoom
view-zoom-in = Ingrandisci
view-zoom-out = Riduci
view-fit-width = Adatta alla larghezza
view-fit-page = Adatta alla pagina
view-actual-size = Dimensioni effettive
view-layout = Disposizione delle pagine
view-single-page = Pagina singola
view-continuous = Scorrimento continuo
view-two-pages = Due pagine
view-two-pages-cover = Due pagine con copertina
view-rotate-right = Ruota a destra
view-rotate-left = Ruota a sinistra
view-dark-pages = Pagine scure
view-full-screen = Schermo intero
view-leave-full-screen = Esci da schermo intero
view-presentation = Presentazione
view-end-presentation = Termina presentazione
view-hide-controls = Nascondi controlli
view-show-controls = Mostra controlli
view-controls-hidden = { $key } mostra di nuovo i controlli
view-black-screen = Schermo nero

search-open = Cerca
search-field = Cerca nel documento
search-close = Chiudi ricerca
search-clear = Cancella ricerca
search-position = { $number } di { $count }
search-count =
    { $count ->
        [one] { $count } risultato
       *[other] { $count } risultati
    }
search-count-limit = Più di { $count } risultati
search-none = Nessun risultato
search-running = Ricerca in corso…
search-reading = Pagine lette: { $number } di { $count }
search-similar = Grafia simile
search-next = Risultato successivo
search-previous = Risultato precedente
search-options = Opzioni di ricerca
search-match-case = Maiuscole/minuscole
search-whole-words = Parole intere
search-no-text = Questo documento non contiene testo in cui cercare. Probabilmente è una scansione.

text-copy = Copia
text-select-all = Seleziona tutto
text-copied = Copiato
text-search-selection = Cerca la selezione

link-title = Aprire questo indirizzo web?
link-hint = L’indirizzo proviene dal documento. Meglio aprirlo solo se sembra affidabile.
link-open = Apri nel browser
link-copy = Copia indirizzo
link-mail-title = Scrivere a questo indirizzo e-mail?
link-mail-open = Scrivi e-mail
link-to-page = Vai a pagina { $number }
link-blocked = Questo link avvia un programma o apre un altro file. Recto non apre link di questo tipo.
link-broken = Questo link non porta da nessuna parte. La destinazione non è nel documento.

annotate-start = Annota
annotate-done = Fine
annotate-tools = Strumenti di annotazione
annotate-select = Seleziona
annotate-highlight = Evidenzia
annotate-underline = Sottolinea
annotate-strike-out = Barra testo
annotate-squiggly = Sottolineatura ondulata
annotate-draw = Disegna
annotate-text = Testo
annotate-note = Nota
annotate-signature = Firma
annotate-picture = Immagine
annotate-color = Colore
annotate-more-colors = Altri colori
annotate-thickness = Spessore
annotate-thin = Sottile
annotate-medium = Medio
annotate-thick = Spesso
annotate-opacity = Opacità
annotate-text-size = Dimensione del testo
annotate-font = Carattere
annotate-font-sans = Senza grazie
annotate-font-serif = Con grazie
annotate-font-mono = Larghezza fissa
annotate-alignment = Allineamento
annotate-align-left = Allinea a sinistra
annotate-align-center = Centra
annotate-align-right = Allinea a destra
annotate-smaller-text = Testo più piccolo
annotate-larger-text = Testo più grande
annotate-missing-characters = Questi caratteri non possono essere mostrati qui: { $characters }

edit-undo = Annulla
edit-redo = Ripeti
edit-delete = Elimina
edit-refused-page = Questa pagina non può essere modificata.
edit-refused-annotation = Questa annotazione è protetta e non può essere modificata.
edit-cut = Taglia
edit-paste = Incolla

color-yellow = Giallo
color-green = Verde
color-blue = Blu
color-pink = Rosa
color-red = Rosso
color-orange = Arancione
color-purple = Viola
color-black = Nero
color-gray = Grigio
color-white = Bianco

note-placeholder = Scrivi una nota
note-add = Aggiungi nota
note-edit = Modifica nota
note-show = Mostra nota
note-empty = Nessun testo
note-reply-by = Risposta di { $author }
note-by = { $author }, { $date }
note-author-unknown = Autore sconosciuto

list-title = Annotazioni
list-empty = Ancora nessuna annotazione
list-empty-hint = Evidenziazioni, disegni e note compaiono qui.
list-count =
    { $count ->
        [one] { $count } annotazione
       *[other] { $count } annotazioni
    }
list-highlight = Evidenziazione
list-underline = Sottolineatura
list-strike-out = Testo barrato
list-squiggly = Sottolineatura ondulata
list-drawing = Disegno
list-text = Testo
list-note = Nota
list-picture = Immagine
list-signature = Firma
list-other = Altra annotazione
list-deleted =
    { $count ->
        [one] { $count } annotazione eliminata
       *[other] { $count } annotazioni eliminate
    }

signature-new = Nuova firma
signature-draw = Disegna
signature-type = Digita
signature-picture = Immagine
signature-draw-hint = Firma qui
signature-type-hint = Digita il nome
signature-clear = Cancella
signature-place = Inserisci
signature-remember = Conserva per la prossima volta
signature-forget = Rimuovi firma
signature-is-picture = Viene aggiunta solo un’immagine della firma. Non è una firma digitale.

picture-choose = Scegli immagine…
picture-too-large = L’immagine è troppo grande. Sceglierne una più piccola.
picture-unreadable = Impossibile leggere l’immagine. Sono supportati i file PNG e JPEG.

form-text-field = Campo di testo
form-check-box = Casella di controllo
form-option = Pulsante di opzione
form-list = Elenco
form-menu = Menu a discesa
form-button = Pulsante
form-signature-field = Campo firma
form-unnamed-field = Campo senza nome
form-required = Obbligatorio
form-required-missing =
    { $count ->
        [one] { $count } campo obbligatorio è vuoto
       *[other] { $count } campi obbligatori sono vuoti
    }
form-show-missing = Mostra campo
form-locked = Questo campo non è modificabile.
form-length =
    { $count ->
        [one] Massimo { $count } carattere
       *[other] Massimo { $count } caratteri
    }
form-choose = Scegli
form-show-fields = Evidenzia i campi del modulo
form-reset = Reimposta modulo…
form-reset-title = Cancellare tutti i dati inseriti in questo modulo?
form-reset-text = I campi tornano ai valori originali.
form-unsupported-title = Questo modulo non può essere compilato qui
form-unsupported-text = Usa XFA, un formato che Recto non supporta.
form-calculated = I campi calcolati non vengono aggiornati. Controllare i totali.
form-script-button = Questo pulsante esegue uno script. Recto non esegue script.
form-signature-unsupported = Recto non può apporre firme digitali.
form-button-inactive = I pulsanti dei moduli non hanno funzione in Recto.

password-title = “{ $name }” è protetto
password-text = Per aprire il documento serve la password.
password-field = Password
password-open = Apri
password-wrong = Password errata. Controllare maiuscole e minuscole.
password-show = Mostra password
password-hide = Nascondi password

open-failed-title = Impossibile aprire “{ $name }”
open-failed-damaged = Il file è danneggiato. Una nuova copia può risolvere il problema.
open-failed-not-pdf = Il file non è un PDF.
open-failed-empty = Il file è vuoto. Una nuova copia può risolvere il problema.
open-failed-encryption = Il file usa un tipo di crittografia che Recto non supporta.
open-failed-too-demanding = Il file richiede troppa memoria o troppo tempo per aprirsi.
open-failed-missing = Il file non esiste più o è stato spostato.
open-failed-permission = Manca l’autorizzazione per leggere il file.
open-failed-other = Impossibile leggere il file: { $reason }
open-running = Apertura in corso…

draw-failed-title = Impossibile visualizzare questa pagina
draw-failed-damaged = La pagina è danneggiata.
draw-failed-slow = La visualizzazione della pagina ha richiesto troppo tempo.
draw-failed-memory = La pagina richiede troppa memoria.
draw-running = Disegno della pagina…

start-failed-title = Recto non può aprire una finestra
start-failed-drivers = I driver grafici di questo computer potrebbero mancare o essere danneggiati.

save-failed-title = “{ $name }” non è stato salvato
save-failed-read-only = Il file è di sola lettura. Salvarlo con un altro nome.
save-failed-folder = Non è possibile creare file in questa cartella. Sceglierne un’altra.
save-failed-space = Lo spazio su disco non è sufficiente. Liberare spazio o scegliere un’altra posizione.
save-failed-damaged = Il file è troppo danneggiato per salvarvi modifiche.
save-failed-encryption = Questo tipo di crittografia non permette di salvare modifiche.
save-failed-other = Impossibile scrivere il file: { $reason }

signed-title = Questo documento è firmato digitalmente
signed-text = Salvando le modifiche, la firma non sarà più valida. Una copia lascia intatto il documento firmato.
signed-text-later-change = La firma resta valida, ma il documento risulterà modificato dopo la firma. Una copia lascia intatto il documento firmato.
restricted-hint = L’autore non ha previsto modifiche a questo documento. Sono comunque possibili.
signed-save-copy = Salva una copia…
signed-save-anyway = Salva comunque

print-open = Stampa…
print-start = Stampa
print-printer = Stampante
print-no-printer = Nessuna stampante trovata
print-copies = Copie
print-pages = Pagine
print-all-pages = Tutte le pagine
print-current-page = Pagina corrente
print-range = Intervallo di pagine
print-range-example = Ad esempio 1-5, 8
print-range-invalid = Indicare le pagine in questo modo: 1-5, 8.
print-paper = Formato carta
print-orientation = Orientamento
print-portrait = Verticale
print-landscape = Orizzontale
print-scale = Scala
print-fit-paper = Adatta al foglio
print-double-sided = Fronte/retro
print-grayscale = Bianco e nero
print-annotations = Stampa annotazioni
print-progress = Stampa della pagina { $number } di { $count }
print-done = Inviato alla stampante
print-failed = Stampa non riuscita: { $reason }
print-automatic = Automatico
print-pages-all = Tutte
print-pages-current = Corrente
print-pages-range = Intervallo
print-borderless = Senza bordi
print-searching = Ricerca di stampanti…
print-connecting = Connessione…
print-waiting = In attesa della finestra di stampa
print-restricted-hint = L’autore non ha previsto la stampa di questo documento. È comunque possibile.
print-unprotected-hint = La password non protegge le pagine stampate né la copia che il servizio di stampa conserva per un certo periodo.
print-saved-unprotected = La password non protegge questo file.
print-range-beyond =
    { $count ->
        [one] Il documento ha solo { $count } pagina.
       *[other] Il documento ha solo { $count } pagine.
    }
print-sheet = Foglio { $number } di { $count }
print-previous-sheet = Foglio precedente
print-next-sheet = Foglio successivo
print-fewer-copies = Meno copie
print-more-copies = Più copie
print-smaller = Riduci
print-larger = Ingrandisci
print-printer-paused = La stampante è in pausa. Stamperà quando verrà riattivata.
print-problem-no-service = Il servizio di stampa di questo computer non è in esecuzione.
print-problem-gone = La stampante non è più disponibile.
print-problem-refuses = Al momento la stampante non accetta documenti.
print-problem-sign-in = La stampante richiede un nome utente e una password.
print-problem-format = La stampante non può stampare questo tipo di documento.
print-problem-connection = La connessione al servizio di stampa si è interrotta.
print-problem-page = Impossibile disegnare la pagina { $number }.

settings-title = Impostazioni
settings-open = Impostazioni…
settings-general = Generali
settings-reading = Lettura
settings-language = Lingua
settings-language-system = Lingua di sistema
settings-appearance = Aspetto
settings-appearance-system = Sistema
settings-appearance-light = Chiaro
settings-appearance-dark = Scuro
settings-glass = Effetto vetro
settings-glass-clear = Trasparente
settings-glass-frosted = Satinato
settings-reduce-motion = Riduci movimento
settings-reduce-motion-hint = Sostituisce i movimenti con dissolvenze.
settings-reopen = Riapri gli ultimi documenti
settings-reopen-hint = Ogni documento si apre dove si è interrotta la lettura.
settings-default-zoom = Zoom predefinito
settings-default-layout = Disposizione predefinita
settings-dark-pages = Pagine scure in modalità scura
settings-author = Nome nelle annotazioni
settings-recognition = Riconosci testo nelle immagini
settings-recognition-hint = Permette di cercare in scansioni e testi scritti a mano. Tutto resta su questo computer.
settings-recognition-forget = Elimina testo riconosciuto
settings-recognition-forgotten = Il testo riconosciuto è stato eliminato, i documenti sono invariati
settings-recognition-not-forgotten = Il testo riconosciuto non è stato eliminato: { $reason }
settings-restore = Ripristina valori predefiniti
settings-failed = Le impostazioni non sono state salvate: { $reason }
settings-author-none = Nessun nome

shortcuts-title = Scorciatoie da tastiera
shortcuts-files = File e finestre
shortcuts-reading = Lettura
shortcuts-search = Ricerca
shortcuts-annotating = Annotazioni

key-control = Ctrl
key-shift = Maiusc
key-alt = Alt
key-escape = Esc
key-enter = Invio
key-space = Spazio
key-tab = Tab
key-delete = Canc
key-backspace = Backspace
key-home = Home
key-end = Fine
key-page-up = Pag su
key-page-down = Pag giù

info-title = Informazioni sul documento
info-open = Informazioni sul documento…
info-file = File
info-folder = Cartella
info-size = Dimensione
info-page-size = Formato pagina
info-page-dimensions = { $width } × { $height } mm
info-document-title = Titolo
info-author = Autore
info-subject = Oggetto
info-keywords = Parole chiave
info-created = Creato
info-modified = Modificato
info-program = Creato con
info-producer = PDF prodotto da
info-version = Versione PDF
info-encryption = Crittografia
info-encryption-none = Nessuna
info-encryption-password = Protetto da password
info-signature = Firma digitale
info-signature-none = Nessuna
info-signature-present = Presente
info-unknown = Non specificato

about-title = Informazioni su Recto
about-version = Versione { $version }
about-tagline = Un lettore PDF veloce
about-license = Software libero con licenza GNU GPL 3 o successiva, senza garanzia
about-components = Componenti open source
about-source = Codice sorgente
about-report = Segnala un problema
about-translate = Contribuisci alla traduzione
about-copy-details = Copia dettagli versione
