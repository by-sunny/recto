language-name = English
language-plural-one = i = 1
language-decimal = {"."}
language-group = {","}
language-group-from = 1000
language-percent = { $value }%
language-month =
    { $month ->
        [1] Jan
        [2] Feb
        [3] Mar
        [4] Apr
        [5] May
        [6] Jun
        [7] Jul
        [8] Aug
        [9] Sep
        [10] Oct
        [11] Nov
       *[12] Dec
    }
language-date = { $month } { $day }, { $year }
language-time =
    { $hour12 }:{ $minute } { $half ->
        [am] AM
       *[pm] PM
    }
language-date-time = { $date }, { $time }
language-bytes =
    { $count ->
        [one] { $count } byte
       *[other] { $count } bytes
    }
language-kilobytes = { $value } kB
language-megabytes = { $value } MB
language-gigabytes = { $value } GB

common-cancel = Cancel
common-close = Close
common-continue = Continue
common-back = Back
common-retry = Try again
common-reset = Reset
common-more = More
common-on = On
common-off = Off

window-toolbar = Toolbar
window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore
window-close = Close

menu-file = File
menu-edit = Edit
menu-view = View
menu-go = Go
menu-window = Window
menu-help = Help
menu-services = Services
menu-hide-app = Hide Recto
menu-hide-others = Hide others
menu-show-all = Show all
menu-minimize = Minimize
menu-quit = Quit Recto

file-open = Open…
file-open-recent = Open recent
file-recent-empty = No recent documents
file-recent-clear = Clear list
file-new-window = New window
file-show-in-folder = Show in folder
file-close-tab = Close tab
file-close-other-tabs = Close other tabs
file-close-window = Close window
file-reopen-tab = Reopen closed tab
file-next-tab = Next tab
file-previous-tab = Previous tab
file-tabs = Open documents
file-save = Save
file-save-as = Save as…
file-save-copy = Save a copy…
file-saved = Saved
file-saved-as = Saved as “{ $name }”
file-edited = Edited
file-read-only = Read only
file-untitled = Untitled
file-copy-suffix = { $name } (copy)
file-kind-pdf = PDF documents
file-kind-image = Images
file-kind-all = All files
file-recent-forget = Remove from list

welcome-title = Open a PDF
welcome-hint = Drop a file here or choose one.
welcome-choose = Choose file…
welcome-recent = Recently opened
welcome-drop = Drop to open
welcome-drop-unsupported = Only PDF files can be opened

unsaved-title = Save changes to “{ $name }”?
unsaved-title-several =
    { $count ->
        [one] Save changes to { $count } document?
       *[other] Save changes to { $count } documents?
    }
unsaved-text = Without saving, the changes are lost.
unsaved-save = Save
unsaved-save-all = Save all
unsaved-discard = Don’t save

changed-title = “{ $name }” was changed by another program
changed-text = This window also has unsaved changes. Reloading discards them.
changed-reload = Reload
changed-keep = Keep open version
changed-reloaded = Document reloaded
changed-overwrite = Overwrite
changed-save-text = Overwriting replaces the other version.
changed-missing-title = “{ $name }” was moved or deleted
changed-missing-text = The document stays open. Saving creates the file again.

replace-title = “{ $name }” already exists
replace-text = Saving replaces the existing file.
replace-confirm = Replace
recovered-hint = Recto was closed unexpectedly. The unsaved changes are back.

sidebar-show = Show sidebar
sidebar-hide = Hide sidebar
sidebar-pages = Pages
sidebar-contents = Contents
sidebar-contents-empty = This document has no table of contents.
sidebar-annotations = Annotations
sidebar-expand = Expand
sidebar-collapse = Collapse

page-label = Page { $number }
page-position = Page { $number } of { $count }
page-position-short = { $number } of { $count }
page-position-named = { $name } ({ $number } of { $count })
page-count =
    { $count ->
        [one] { $count } page
       *[other] { $count } pages
    }
page-go-to = Go to page…
page-number = Page number
page-number-invalid = Enter a number from 1 to { $count }.
page-go = Go
page-next = Next page
page-previous = Previous page
page-first = First page
page-last = Last page
page-back = Previous view
page-forward = Next view
page-in-document = Position in document

view-zoom = Zoom
view-zoom-in = Zoom in
view-zoom-out = Zoom out
view-fit-width = Fit width
view-fit-page = Fit page
view-actual-size = Actual size
view-layout = Page layout
view-single-page = Single page
view-continuous = Continuous
view-two-pages = Two pages
view-two-pages-cover = Two pages with cover
view-rotate-right = Rotate right
view-rotate-left = Rotate left
view-dark-pages = Dark pages
view-full-screen = Full screen
view-leave-full-screen = Leave full screen
view-presentation = Presentation
view-end-presentation = End presentation
view-hide-controls = Hide controls
view-show-controls = Show controls
view-controls-hidden = Press { $key } to show the controls
view-black-screen = Black screen

search-open = Search
search-field = Search in document
search-close = Close search
search-clear = Clear search
search-position = { $number } of { $count }
search-count =
    { $count ->
        [one] { $count } result
       *[other] { $count } results
    }
search-count-limit = More than { $count } results
search-none = No results
search-running = Searching…
search-reading = { $number } of { $count } pages read
search-similar = Similar spelling
search-next = Next result
search-previous = Previous result
search-options = Search options
search-match-case = Match case
search-whole-words = Whole words
search-no-text = This document has no searchable text. It is probably a scan.

text-copy = Copy
text-select-all = Select all
text-copied = Copied
text-search-selection = Search for selection

link-title = Open this web address?
link-hint = The address comes from the document. Open it only if it looks trustworthy.
link-open = Open in browser
link-copy = Copy address
link-mail-title = Write to this email address?
link-mail-open = Write email
link-to-page = Go to page { $number }
link-blocked = This link starts a program or opens another file. Recto does not open such links.
link-broken = This link leads nowhere. Its target is missing from the document.

annotate-start = Annotate
annotate-done = Done
annotate-tools = Annotation tools
annotate-select = Select
annotate-highlight = Highlight
annotate-underline = Underline
annotate-strike-out = Strike out
annotate-squiggly = Squiggly underline
annotate-draw = Draw
annotate-text = Text
annotate-note = Note
annotate-signature = Signature
annotate-picture = Picture
annotate-color = Color
annotate-more-colors = More colors
annotate-thickness = Thickness
annotate-thin = Thin
annotate-medium = Medium
annotate-thick = Thick
annotate-opacity = Opacity
annotate-text-size = Text size
annotate-font = Font
annotate-font-sans = Sans serif
annotate-font-serif = Serif
annotate-font-mono = Monospaced
annotate-alignment = Alignment
annotate-align-left = Align left
annotate-align-center = Center
annotate-align-right = Align right
annotate-smaller-text = Smaller text
annotate-larger-text = Larger text
annotate-missing-characters = These characters cannot be shown here: { $characters }

edit-undo = Undo
edit-redo = Redo
edit-delete = Delete
edit-refused-page = This page cannot be changed.
edit-refused-annotation = This annotation is protected and cannot be changed.
edit-cut = Cut
edit-paste = Paste

color-yellow = Yellow
color-green = Green
color-blue = Blue
color-pink = Pink
color-red = Red
color-orange = Orange
color-purple = Purple
color-black = Black
color-gray = Gray
color-white = White

note-placeholder = Write a note
note-add = Add note
note-edit = Edit note
note-show = Show note
note-empty = No text
note-reply-by = Reply by { $author }
note-by = { $author }, { $date }
note-author-unknown = Unknown author

list-title = Annotations
list-empty = No annotations yet
list-empty-hint = Highlights, drawings and notes appear here.
list-count =
    { $count ->
        [one] { $count } annotation
       *[other] { $count } annotations
    }
list-highlight = Highlight
list-underline = Underline
list-strike-out = Strikeout
list-squiggly = Squiggly underline
list-drawing = Drawing
list-text = Text
list-note = Note
list-picture = Picture
list-signature = Signature
list-other = Other annotation
list-deleted =
    { $count ->
        [one] { $count } annotation deleted
       *[other] { $count } annotations deleted
    }

signature-new = New signature
signature-draw = Draw
signature-type = Type
signature-picture = Picture
signature-draw-hint = Sign here
signature-type-hint = Type your name
signature-clear = Clear
signature-place = Insert
signature-remember = Keep for next time
signature-forget = Remove signature
signature-is-picture = Only a picture of the signature is added. This is not a digital signature.

picture-choose = Choose picture…
picture-too-large = The picture is too large. Choose a smaller one.
picture-unreadable = The picture cannot be read. PNG and JPEG files work.

form-text-field = Text field
form-check-box = Checkbox
form-option = Radio button
form-list = List
form-menu = Drop-down menu
form-button = Button
form-signature-field = Signature field
form-unnamed-field = Unnamed field
form-required = Required
form-required-missing =
    { $count ->
        [one] { $count } required field is empty
       *[other] { $count } required fields are empty
    }
form-show-missing = Show field
form-locked = This field cannot be changed.
form-length =
    { $count ->
        [one] At most { $count } character
       *[other] At most { $count } characters
    }
form-choose = Choose
form-show-fields = Highlight form fields
form-reset = Reset form…
form-reset-title = Clear all entries in this form?
form-reset-text = The fields return to their original values.
form-unsupported-title = This form cannot be filled in here
form-unsupported-text = It uses XFA, a format that Recto does not support.
form-calculated = Calculated fields are not updated. Check the totals.
form-script-button = This button runs a script. Recto does not run scripts.
form-signature-unsupported = Recto cannot sign digitally.
form-button-inactive = Buttons in forms have no function in Recto.

password-title = “{ $name }” is protected
password-text = Enter the password to open the document.
password-field = Password
password-open = Open
password-wrong = Wrong password. Check upper and lower case.
password-show = Show password
password-hide = Hide password

open-failed-title = “{ $name }” cannot be opened
open-failed-damaged = The file is damaged. A new copy may help.
open-failed-not-pdf = The file is not a PDF.
open-failed-empty = The file is empty. A new copy may help.
open-failed-encryption = The file uses a type of encryption that Recto does not support.
open-failed-too-demanding = The file needs too much memory or time to open.
open-failed-missing = The file no longer exists or was moved.
open-failed-permission = Permission to read the file is missing.
open-failed-other = The file cannot be read: { $reason }
open-running = Opening…

draw-failed-title = This page cannot be displayed
draw-failed-damaged = The page is damaged.
draw-failed-slow = Drawing the page took too long.
draw-failed-memory = The page needs too much memory.
draw-running = Drawing page…

start-failed-title = Recto cannot open a window
start-failed-drivers = The graphics drivers of this computer may be missing or damaged.

save-failed-title = “{ $name }” was not saved
save-failed-read-only = The file is read only. Save it under a different name.
save-failed-folder = No files can be created in this folder. Choose another one.
save-failed-space = There is not enough disk space. Free up space or choose another location.
save-failed-damaged = The file is too damaged to add changes to it.
save-failed-encryption = Changes cannot be saved with this type of encryption.
save-failed-other = The file cannot be written: { $reason }

signed-title = This document is digitally signed
signed-text = Saving changes makes the signature invalid. A copy leaves the signed document as it is.
signed-text-later-change = The signature stays valid, but the document counts as changed after signing. A copy leaves the signed document as it is.
restricted-hint = The author did not intend this document to be changed. Changes are possible anyway.
signed-save-copy = Save a copy…
signed-save-anyway = Save anyway

print-open = Print…
print-start = Print
print-printer = Printer
print-no-printer = No printer found
print-copies = Copies
print-pages = Pages
print-all-pages = All pages
print-current-page = Current page
print-range = Page range
print-range-example = For example 1-5, 8
print-range-invalid = Enter pages like 1-5, 8.
print-paper = Paper size
print-orientation = Orientation
print-portrait = Portrait
print-landscape = Landscape
print-scale = Scale
print-fit-paper = Fit to paper
print-double-sided = Double-sided
print-grayscale = Black and white
print-annotations = Print annotations
print-progress = Printing page { $number } of { $count }
print-done = Sent to printer
print-failed = Printing failed: { $reason }
print-automatic = Automatic
print-pages-all = All
print-pages-current = Current
print-pages-range = Range
print-borderless = Borderless
print-searching = Looking for printers…
print-connecting = Connecting…
print-waiting = Waiting for the print dialog
print-restricted-hint = The author did not intend this document to be printed. Printing is possible anyway.
print-unprotected-hint = The password does not protect the printed pages or the copy that the print service keeps for a while.
print-saved-unprotected = The password does not protect this file.
print-range-beyond =
    { $count ->
        [one] The document has only { $count } page.
       *[other] The document has only { $count } pages.
    }
print-sheet = Sheet { $number } of { $count }
print-previous-sheet = Previous sheet
print-next-sheet = Next sheet
print-fewer-copies = Fewer copies
print-more-copies = More copies
print-smaller = Smaller
print-larger = Larger
print-printer-paused = The printer is paused. It prints as soon as it is resumed.
print-problem-no-service = The print service of this computer is not running.
print-problem-gone = The printer is no longer available.
print-problem-refuses = The printer does not accept documents at the moment.
print-problem-sign-in = The printer asks for a user name and password.
print-problem-format = The printer cannot print this kind of document.
print-problem-connection = The connection to the print service was lost.
print-problem-page = Page { $number } cannot be drawn.

settings-title = Settings
settings-open = Settings…
settings-general = General
settings-reading = Reading
settings-language = Language
settings-language-system = System language
settings-appearance = Appearance
settings-appearance-system = System
settings-appearance-light = Light
settings-appearance-dark = Dark
settings-glass = Glass effect
settings-glass-clear = Clear
settings-glass-frosted = Frosted
settings-reduce-motion = Reduce motion
settings-reduce-motion-hint = Replaces movement with gentle fades.
settings-reopen = Reopen last documents
settings-reopen-hint = Continues each document where reading stopped.
settings-default-zoom = Default zoom
settings-default-layout = Default page layout
settings-dark-pages = Dark pages in dark mode
settings-author = Name on annotations
settings-recognition = Recognize text in pictures
settings-recognition-hint = Makes scans and handwriting searchable. Everything stays on this computer.
settings-recognition-forget = Delete recognized text
settings-recognition-forgotten = The recognized text was deleted, the documents are unchanged
settings-recognition-not-forgotten = The recognized text was not deleted: { $reason }
settings-restore = Restore defaults
settings-failed = The settings were not saved: { $reason }
settings-author-none = No name

shortcuts-title = Keyboard shortcuts
shortcuts-files = Files and windows
shortcuts-reading = Reading
shortcuts-search = Search
shortcuts-annotating = Annotating

key-control = Ctrl
key-shift = Shift
key-alt = Alt
key-escape = Esc
key-enter = Enter
key-space = Space
key-tab = Tab
key-delete = Delete
key-backspace = Backspace
key-home = Home
key-end = End
key-page-up = Page Up
key-page-down = Page Down

info-title = Document info
info-open = Document info…
info-file = File
info-folder = Folder
info-size = Size
info-page-size = Page size
info-page-dimensions = { $width } × { $height } mm
info-document-title = Title
info-author = Author
info-subject = Subject
info-keywords = Keywords
info-created = Created
info-modified = Modified
info-program = Created with
info-producer = PDF produced by
info-version = PDF version
info-encryption = Encryption
info-encryption-none = None
info-encryption-password = Password protected
info-signature = Digital signature
info-signature-none = None
info-signature-present = Present
info-unknown = Not specified

about-title = About Recto
about-version = Version { $version }
about-tagline = A fast PDF viewer
about-license = Free software under the GNU GPL 3 or later, without any warranty
about-components = Open source components
about-source = Source code
about-report = Report a problem
about-translate = Help translate
about-copy-details = Copy version details
