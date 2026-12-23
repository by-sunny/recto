language-name = Polski
language-plural-one = i = 1 and v = 0
language-plural-few = v = 0 and i % 10 = 2..4 and i % 100 != 12..14
language-plural-many = v = 0 and i != 1 and i % 10 = 0..1 or v = 0 and i % 10 = 5..9 or v = 0 and i % 100 = 12..14
language-decimal = {","}
language-group = {"\u00A0"}
language-group-from = 10000
language-percent = { $value }%
language-month =
    { $month ->
        [1] sty
        [2] lut
        [3] mar
        [4] kwi
        [5] maj
        [6] cze
        [7] lip
        [8] sie
        [9] wrz
        [10] paź
        [11] lis
       *[12] gru
    }
language-date = { $day } { $month } { $year }
language-time = { $hour }:{ $minute }
language-date-time = { $date }, { $time }
language-bytes =
    { $count ->
        [one] { $count } bajt
        [few] { $count } bajty
       *[many] { $count } bajtów
    }
language-kilobytes = { $value } kB
language-megabytes = { $value } MB
language-gigabytes = { $value } GB

common-cancel = Anuluj
common-close = Zamknij
common-continue = Kontynuuj
common-back = Wstecz
common-retry = Spróbuj ponownie
common-reset = Zresetuj
common-more = Więcej
common-on = Wł.
common-off = Wył.

window-toolbar = Pasek narzędzi
window-minimize = Zminimalizuj
window-maximize = Zmaksymalizuj
window-restore = Przywróć
window-close = Zamknij

menu-file = Plik
menu-edit = Edycja
menu-view = Widok
menu-go = Idź
menu-window = Okno
menu-help = Pomoc
menu-services = Usługi
menu-hide-app = Ukryj Recto
menu-hide-others = Ukryj pozostałe
menu-show-all = Pokaż wszystkie
menu-minimize = Zminimalizuj
menu-quit = Zakończ Recto

file-open = Otwórz…
file-open-recent = Otwórz ostatnie
file-recent-empty = Brak ostatnio otwieranych dokumentów
file-recent-clear = Wyczyść listę
file-new-window = Nowe okno
file-show-in-folder = Pokaż w folderze
file-close-tab = Zamknij kartę
file-close-other-tabs = Zamknij inne karty
file-close-window = Zamknij okno
file-reopen-tab = Przywróć zamkniętą kartę
file-next-tab = Następna karta
file-previous-tab = Poprzednia karta
file-tabs = Otwarte dokumenty
file-save = Zapisz
file-save-as = Zapisz jako…
file-save-copy = Zapisz kopię…
file-saved = Zapisano
file-saved-as = Zapisano jako „{ $name }”
file-edited = Zmieniony
file-read-only = Tylko do odczytu
file-untitled = Bez tytułu
file-copy-suffix = { $name } (kopia)
file-kind-pdf = Dokumenty PDF
file-kind-image = Obrazy
file-kind-all = Wszystkie pliki
file-recent-forget = Usuń z listy

welcome-title = Otwórz plik PDF
welcome-hint = Upuść plik tutaj lub wybierz go z dysku.
welcome-choose = Wybierz plik…
welcome-recent = Ostatnio otwierane
welcome-drop = Upuść, aby otworzyć
welcome-drop-unsupported = Można otwierać tylko pliki PDF

unsaved-title = Zapisać zmiany w dokumencie „{ $name }”?
unsaved-title-several =
    { $count ->
        [one] Zapisać zmiany w { $count } dokumencie?
        [few] Zapisać zmiany w { $count } dokumentach?
       *[many] Zapisać zmiany w { $count } dokumentach?
    }
unsaved-text = Niezapisane zmiany zostaną utracone.
unsaved-save = Zapisz
unsaved-save-all = Zapisz wszystkie
unsaved-discard = Nie zapisuj

changed-title = Plik „{ $name }” został zmieniony przez inny program
changed-text = W tym oknie są też niezapisane zmiany. Po ponownym wczytaniu zostaną utracone.
changed-reload = Wczytaj ponownie
changed-keep = Zachowaj otwartą wersję
changed-reloaded = Wczytano dokument ponownie
changed-overwrite = Zastąp
changed-save-text = Zastąpienie usunie drugą wersję.
changed-missing-title = Plik „{ $name }” został przeniesiony lub usunięty
changed-missing-text = Dokument pozostaje otwarty. Zapisanie utworzy plik na nowo.

replace-title = Plik „{ $name }” już istnieje
replace-text = Zapisanie zastąpi istniejący plik.
replace-confirm = Zastąp
recovered-hint = Program Recto został nieoczekiwanie zamknięty. Niezapisane zmiany zostały odzyskane.

sidebar-show = Pokaż panel boczny
sidebar-hide = Ukryj panel boczny
sidebar-pages = Strony
sidebar-contents = Spis treści
sidebar-contents-empty = Ten dokument nie ma spisu treści.
sidebar-annotations = Adnotacje
sidebar-expand = Rozwiń
sidebar-collapse = Zwiń

page-label = Strona { $number }
page-position = Strona { $number } z { $count }
page-position-short = { $number } z { $count }
page-position-named = { $name } ({ $number } z { $count })
page-count =
    { $count ->
        [one] { $count } strona
        [few] { $count } strony
       *[many] { $count } stron
    }
page-go-to = Przejdź do strony…
page-number = Numer strony
page-number-invalid = Wpisz liczbę od 1 do { $count }.
page-go = Przejdź
page-next = Następna strona
page-previous = Poprzednia strona
page-first = Pierwsza strona
page-last = Ostatnia strona
page-back = Poprzedni widok
page-forward = Następny widok
page-in-document = Położenie w dokumencie

view-zoom = Powiększenie
view-zoom-in = Powiększ
view-zoom-out = Pomniejsz
view-fit-width = Dopasuj do szerokości
view-fit-page = Dopasuj do strony
view-actual-size = Rzeczywisty rozmiar
view-layout = Układ stron
view-single-page = Jedna strona
view-continuous = Przewijanie ciągłe
view-two-pages = Dwie strony
view-two-pages-cover = Dwie strony z okładką
view-rotate-right = Obróć w prawo
view-rotate-left = Obróć w lewo
view-dark-pages = Ciemne strony
view-full-screen = Pełny ekran
view-leave-full-screen = Wyjdź z pełnego ekranu
view-presentation = Prezentacja
view-end-presentation = Zakończ prezentację
view-hide-controls = Ukryj elementy sterujące
view-show-controls = Pokaż elementy sterujące
view-controls-hidden = Naciśnij { $key }, aby znów pokazać elementy sterujące
view-black-screen = Czarny ekran

search-open = Szukaj
search-field = Szukaj w dokumencie
search-close = Zamknij wyszukiwanie
search-clear = Wyczyść wyszukiwanie
search-position = { $number } z { $count }
search-count =
    { $count ->
        [one] { $count } wynik
        [few] { $count } wyniki
       *[many] { $count } wyników
    }
search-count-limit = Ponad { $count } wyników
search-none = Brak wyników
search-running = Wyszukiwanie…
search-reading = Przeczytano { $number } z { $count } stron
search-similar = Podobna pisownia
search-next = Następny wynik
search-previous = Poprzedni wynik
search-options = Opcje wyszukiwania
search-match-case = Uwzględniaj wielkość liter
search-whole-words = Całe wyrazy
search-no-text = Ten dokument nie zawiera tekstu do przeszukania. Prawdopodobnie jest to skan.

text-copy = Kopiuj
text-select-all = Zaznacz wszystko
text-copied = Skopiowano
text-search-selection = Szukaj zaznaczonego tekstu

link-title = Otworzyć ten adres internetowy?
link-hint = Adres pochodzi z dokumentu. Otwórz go tylko wtedy, gdy budzi zaufanie.
link-open = Otwórz w przeglądarce
link-copy = Kopiuj adres
link-mail-title = Napisać na ten adres e-mail?
link-mail-open = Napisz e-mail
link-to-page = Przejdź do strony { $number }
link-blocked = Ten link uruchamia program lub otwiera inny plik. Recto nie otwiera takich linków.
link-broken = Ten link prowadzi donikąd. W dokumencie brakuje jego celu.

annotate-start = Dodaj adnotacje
annotate-done = Gotowe
annotate-tools = Narzędzia do adnotacji
annotate-select = Zaznacz
annotate-highlight = Wyróżnij
annotate-underline = Podkreśl
annotate-strike-out = Przekreśl
annotate-squiggly = Podkreśl linią falistą
annotate-draw = Rysuj
annotate-text = Tekst
annotate-note = Notatka
annotate-signature = Podpis
annotate-picture = Obraz
annotate-color = Kolor
annotate-more-colors = Więcej kolorów
annotate-thickness = Grubość
annotate-thin = Cienka
annotate-medium = Średnia
annotate-thick = Gruba
annotate-opacity = Krycie
annotate-text-size = Rozmiar tekstu
annotate-font = Czcionka
annotate-font-sans = Bezszeryfowa
annotate-font-serif = Szeryfowa
annotate-font-mono = O stałej szerokości
annotate-alignment = Wyrównanie
annotate-align-left = Wyrównaj do lewej
annotate-align-center = Wyśrodkuj
annotate-align-right = Wyrównaj do prawej
annotate-smaller-text = Mniejszy tekst
annotate-larger-text = Większy tekst
annotate-missing-characters = Tych znaków nie można tu wyświetlić: { $characters }

edit-undo = Cofnij
edit-redo = Ponów
edit-delete = Usuń
edit-refused-page = Tej strony nie można zmienić.
edit-refused-annotation = Ta adnotacja jest chroniona i nie można jej zmienić.
edit-cut = Wytnij
edit-paste = Wklej

color-yellow = Żółty
color-green = Zielony
color-blue = Niebieski
color-pink = Różowy
color-red = Czerwony
color-orange = Pomarańczowy
color-purple = Fioletowy
color-black = Czarny
color-gray = Szary
color-white = Biały

note-placeholder = Napisz notatkę
note-add = Dodaj notatkę
note-edit = Edytuj notatkę
note-show = Pokaż notatkę
note-empty = Brak tekstu
note-reply-by = Odpowiedź: { $author }
note-by = { $author }, { $date }
note-author-unknown = Autor nieznany

list-title = Adnotacje
list-empty = Nie ma jeszcze adnotacji
list-empty-hint = Tutaj pojawią się wyróżnienia, rysunki i notatki.
list-count =
    { $count ->
        [one] { $count } adnotacja
        [few] { $count } adnotacje
       *[many] { $count } adnotacji
    }
list-highlight = Wyróżnienie
list-underline = Podkreślenie
list-strike-out = Przekreślenie
list-squiggly = Podkreślenie faliste
list-drawing = Rysunek
list-text = Tekst
list-note = Notatka
list-picture = Obraz
list-signature = Podpis
list-other = Inna adnotacja
list-deleted =
    { $count ->
        [one] Usunięto { $count } adnotację
        [few] Usunięto { $count } adnotacje
       *[many] Usunięto { $count } adnotacji
    }

signature-new = Nowy podpis
signature-draw = Narysuj
signature-type = Wpisz
signature-picture = Obraz
signature-draw-hint = Podpisz się tutaj
signature-type-hint = Wpisz imię i nazwisko
signature-clear = Wyczyść
signature-place = Wstaw
signature-remember = Zachowaj na następny raz
signature-forget = Usuń podpis
signature-is-picture = Dodawany jest tylko obraz podpisu. To nie jest podpis cyfrowy.

picture-choose = Wybierz obraz…
picture-too-large = Obraz jest za duży. Wybierz mniejszy.
picture-unreadable = Nie można odczytać obrazu. Obsługiwane są pliki PNG i JPEG.

form-text-field = Pole tekstowe
form-check-box = Pole wyboru
form-option = Przycisk opcji
form-list = Lista
form-menu = Lista rozwijana
form-button = Przycisk
form-signature-field = Pole podpisu
form-unnamed-field = Pole bez nazwy
form-required = Wymagane
form-required-missing =
    { $count ->
        [one] { $count } wymagane pole jest puste
        [few] { $count } wymagane pola są puste
       *[many] { $count } wymaganych pól jest pustych
    }
form-show-missing = Pokaż pole
form-locked = Tego pola nie można zmienić.
form-length =
    { $count ->
        [one] Najwyżej { $count } znak
        [few] Najwyżej { $count } znaki
       *[many] Najwyżej { $count } znaków
    }
form-choose = Wybierz
form-show-fields = Wyróżnij pola formularza
form-reset = Zresetuj formularz…
form-reset-title = Usunąć wszystkie dane wpisane w tym formularzu?
form-reset-text = Pola wrócą do pierwotnych wartości.
form-unsupported-title = Tego formularza nie można tutaj wypełnić
form-unsupported-text = Używa formatu XFA, którego Recto nie obsługuje.
form-calculated = Pola obliczane nie są aktualizowane. Sprawdź sumy.
form-script-button = Ten przycisk uruchamia skrypt. Recto nie uruchamia skryptów.
form-signature-unsupported = Recto nie obsługuje składania podpisów cyfrowych.
form-button-inactive = Przyciski w formularzach nie działają w programie Recto.

password-title = Plik „{ $name }” jest chroniony
password-text = Wpisz hasło, aby otworzyć dokument.
password-field = Hasło
password-open = Otwórz
password-wrong = Nieprawidłowe hasło. Sprawdź wielkość liter.
password-show = Pokaż hasło
password-hide = Ukryj hasło

open-failed-title = Nie można otworzyć pliku „{ $name }”
open-failed-damaged = Plik jest uszkodzony. Pomóc może nowa kopia.
open-failed-not-pdf = To nie jest plik PDF.
open-failed-empty = Plik jest pusty. Pomóc może nowa kopia.
open-failed-encryption = Plik jest zaszyfrowany w sposób, którego Recto nie obsługuje.
open-failed-too-demanding = Otwarcie pliku wymaga zbyt dużo pamięci lub czasu.
open-failed-missing = Plik już nie istnieje lub został przeniesiony.
open-failed-permission = Brak uprawnień do odczytu pliku.
open-failed-other = Nie można odczytać pliku: { $reason }
open-running = Otwieranie…

draw-failed-title = Nie można wyświetlić tej strony
draw-failed-damaged = Strona jest uszkodzona.
draw-failed-slow = Wyświetlanie strony trwało zbyt długo.
draw-failed-memory = Strona wymaga zbyt dużo pamięci.
draw-running = Rysowanie strony…

start-failed-title = Recto nie może otworzyć okna
start-failed-drivers = Być może na tym komputerze brakuje sterowników graficznych lub są one uszkodzone.

save-failed-title = Plik „{ $name }” nie został zapisany
save-failed-read-only = Plik jest tylko do odczytu. Zapisz go pod inną nazwą.
save-failed-folder = W tym folderze nie można tworzyć plików. Wybierz inny.
save-failed-space = Na dysku brakuje miejsca. Zwolnij miejsce lub wybierz inną lokalizację.
save-failed-damaged = Plik jest zbyt uszkodzony, aby zapisać w nim zmiany.
save-failed-encryption = Ten rodzaj szyfrowania nie pozwala na zapisywanie zmian.
save-failed-other = Nie można zapisać pliku: { $reason }

signed-title = Ten dokument jest podpisany cyfrowo
signed-text = Zapisanie zmian unieważni podpis. Zapisanie kopii pozostawi podpisany dokument bez zmian.
signed-text-later-change = Podpis pozostanie ważny, ale dokument będzie oznaczony jako zmieniony po podpisaniu. Zapisanie kopii pozostawi podpisany dokument bez zmian.
restricted-hint = Autor nie przewidział zmian w tym dokumencie. Mimo to są możliwe.
signed-save-copy = Zapisz kopię…
signed-save-anyway = Zapisz mimo to

print-open = Drukuj…
print-start = Drukuj
print-printer = Drukarka
print-no-printer = Nie znaleziono drukarki
print-copies = Kopie
print-pages = Strony
print-all-pages = Wszystkie strony
print-current-page = Bieżąca strona
print-range = Zakres stron
print-range-example = Na przykład 1-5, 8
print-range-invalid = Wpisz strony w postaci 1-5, 8.
print-paper = Rozmiar papieru
print-orientation = Orientacja
print-portrait = Pionowa
print-landscape = Pozioma
print-scale = Skala
print-fit-paper = Dopasuj do papieru
print-double-sided = Druk dwustronny
print-grayscale = Druk czarno-biały
print-annotations = Drukuj adnotacje
print-progress = Drukowanie strony { $number } z { $count }
print-done = Wysłano do drukarki
print-failed = Drukowanie nie powiodło się: { $reason }
print-automatic = Automatyczna
print-pages-all = Wszystkie
print-pages-current = Bieżąca
print-pages-range = Zakres
print-borderless = Bez marginesów
print-searching = Szukanie drukarek…
print-connecting = Łączenie…
print-waiting = Oczekiwanie na okno drukowania
print-restricted-hint = Autor nie przewidział drukowania tego dokumentu. Mimo to jest możliwe.
print-unprotected-hint = Hasło nie chroni wydrukowanych stron ani kopii, którą usługa drukowania przechowuje przez pewien czas.
print-saved-unprotected = Hasło nie chroni tego pliku.
print-range-beyond =
    { $count ->
        [one] Dokument ma tylko { $count } stronę.
        [few] Dokument ma tylko { $count } strony.
       *[many] Dokument ma tylko { $count } stron.
    }
print-sheet = Arkusz { $number } z { $count }
print-previous-sheet = Poprzedni arkusz
print-next-sheet = Następny arkusz
print-fewer-copies = Mniej kopii
print-more-copies = Więcej kopii
print-smaller = Zmniejsz
print-larger = Powiększ
print-printer-paused = Drukarka jest wstrzymana. Druk rozpocznie się po wznowieniu.
print-problem-no-service = Usługa drukowania na tym komputerze nie działa.
print-problem-gone = Drukarka nie jest już dostępna.
print-problem-refuses = Drukarka nie przyjmuje teraz dokumentów.
print-problem-sign-in = Drukarka wymaga nazwy użytkownika i hasła.
print-problem-format = Drukarka nie obsługuje tego rodzaju dokumentów.
print-problem-connection = Połączenie z usługą drukowania zostało przerwane.
print-problem-page = Nie można narysować strony { $number }.

settings-title = Ustawienia
settings-open = Ustawienia…
settings-general = Ogólne
settings-reading = Czytanie
settings-language = Język
settings-language-system = Język systemu
settings-appearance = Wygląd
settings-appearance-system = Systemowy
settings-appearance-light = Jasny
settings-appearance-dark = Ciemny
settings-glass = Efekt szkła
settings-glass-clear = Przezroczyste
settings-glass-frosted = Matowe
settings-reduce-motion = Ogranicz ruch
settings-reduce-motion-hint = Zastępuje ruch łagodnym przenikaniem.
settings-reopen = Otwieraj ponownie ostatnie dokumenty
settings-reopen-hint = Każdy dokument otwiera się w miejscu, w którym przerwano czytanie.
settings-default-zoom = Domyślne powiększenie
settings-default-layout = Domyślny układ stron
settings-dark-pages = Ciemne strony w trybie ciemnym
settings-author = Autor adnotacji
settings-recognition = Rozpoznawaj tekst na obrazach
settings-recognition-hint = Umożliwia wyszukiwanie w skanach i piśmie odręcznym. Wszystko pozostaje na tym komputerze.
settings-recognition-forget = Usuń rozpoznany tekst
settings-recognition-forgotten = Usunięto rozpoznany tekst, dokumenty pozostały bez zmian
settings-recognition-not-forgotten = Nie usunięto rozpoznanego tekstu: { $reason }
settings-restore = Przywróć domyślne
settings-failed = Nie zapisano ustawień: { $reason }
settings-author-none = Brak nazwy

shortcuts-title = Skróty klawiszowe
shortcuts-files = Pliki i okna
shortcuts-reading = Czytanie
shortcuts-search = Wyszukiwanie
shortcuts-annotating = Adnotacje

key-control = Ctrl
key-shift = Shift
key-alt = Alt
key-escape = Esc
key-enter = Enter
key-space = Spacja
key-tab = Tab
key-delete = Delete
key-backspace = Backspace
key-home = Home
key-end = End
key-page-up = Page Up
key-page-down = Page Down

info-title = Informacje o dokumencie
info-open = Informacje o dokumencie…
info-file = Plik
info-folder = Folder
info-size = Rozmiar
info-page-size = Rozmiar strony
info-page-dimensions = { $width } × { $height } mm
info-document-title = Tytuł
info-author = Autor
info-subject = Temat
info-keywords = Słowa kluczowe
info-created = Utworzono
info-modified = Zmodyfikowano
info-program = Utworzono w programie
info-producer = PDF wygenerowany przez
info-version = Wersja PDF
info-encryption = Szyfrowanie
info-encryption-none = Brak
info-encryption-password = Ochrona hasłem
info-signature = Podpis cyfrowy
info-signature-none = Nie
info-signature-present = Tak
info-unknown = Nie podano

about-title = O programie Recto
about-version = Wersja { $version }
about-tagline = Szybka przeglądarka PDF
about-license = Wolne oprogramowanie na licencji GNU GPL 3 lub nowszej, bez gwarancji
about-components = Komponenty open source
about-source = Kod źródłowy
about-report = Zgłoś problem
about-translate = Pomóż w tłumaczeniu
about-copy-details = Kopiuj informacje o wersji
