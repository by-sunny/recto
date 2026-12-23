language-name = Español
language-plural-one = i = 1
language-decimal = {","}
language-group = {"."}
language-group-from = 10000
language-percent = { $value } %
language-month =
    { $month ->
        [1] ene
        [2] feb
        [3] mar
        [4] abr
        [5] may
        [6] jun
        [7] jul
        [8] ago
        [9] sept
        [10] oct
        [11] nov
       *[12] dic
    }
language-date = { $day } { $month } { $year }
language-time = { $hour }:{ $minute }
language-date-time = { $date }, { $time }
language-bytes =
    { $count ->
        [one] { $count } byte
       *[other] { $count } bytes
    }
language-kilobytes = { $value } kB
language-megabytes = { $value } MB
language-gigabytes = { $value } GB

common-cancel = Cancelar
common-close = Cerrar
common-continue = Continuar
common-back = Atrás
common-retry = Reintentar
common-reset = Restablecer
common-more = Más
common-on = Activado
common-off = Desactivado

window-toolbar = Barra de herramientas
window-minimize = Minimizar
window-maximize = Maximizar
window-restore = Restaurar
window-close = Cerrar

menu-file = Archivo
menu-edit = Edición
menu-view = Ver
menu-go = Ir
menu-window = Ventana
menu-help = Ayuda
menu-services = Servicios
menu-hide-app = Ocultar Recto
menu-hide-others = Ocultar otros
menu-show-all = Mostrar todo
menu-minimize = Minimizar
menu-quit = Salir de Recto

file-open = Abrir…
file-open-recent = Abrir recientes
file-recent-empty = No hay documentos recientes
file-recent-clear = Borrar lista
file-new-window = Nueva ventana
file-show-in-folder = Mostrar en la carpeta
file-close-tab = Cerrar pestaña
file-close-other-tabs = Cerrar las demás pestañas
file-close-window = Cerrar ventana
file-reopen-tab = Reabrir pestaña cerrada
file-next-tab = Pestaña siguiente
file-previous-tab = Pestaña anterior
file-tabs = Documentos abiertos
file-save = Guardar
file-save-as = Guardar como…
file-save-copy = Guardar una copia…
file-saved = Guardado
file-saved-as = Guardado como “{ $name }”
file-edited = Editado
file-read-only = Solo lectura
file-untitled = Sin título
file-copy-suffix = { $name } (copia)
file-kind-pdf = Documentos PDF
file-kind-image = Imágenes
file-kind-all = Todos los archivos
file-recent-forget = Quitar de la lista

welcome-title = Abrir un PDF
welcome-hint = Basta con arrastrar un archivo aquí o elegirlo.
welcome-choose = Elegir archivo…
welcome-recent = Abiertos recientemente
welcome-drop = Soltar para abrir
welcome-drop-unsupported = Solo se pueden abrir archivos PDF

unsaved-title = ¿Guardar los cambios de “{ $name }”?
unsaved-title-several =
    { $count ->
        [one] ¿Guardar los cambios de { $count } documento?
       *[other] ¿Guardar los cambios de { $count } documentos?
    }
unsaved-text = Si no se guardan, los cambios se perderán.
unsaved-save = Guardar
unsaved-save-all = Guardar todo
unsaved-discard = No guardar

changed-title = Otro programa ha modificado “{ $name }”
changed-text = En esta ventana también hay cambios sin guardar. Se perderán al recargar el archivo.
changed-reload = Recargar
changed-keep = Conservar la versión abierta
changed-reloaded = Documento recargado
changed-overwrite = Sobrescribir
changed-save-text = Al sobrescribir se pierde la otra versión.
changed-missing-title = “{ $name }” se ha movido o eliminado
changed-missing-text = El documento sigue abierto. Al guardarlo se vuelve a crear el archivo.

replace-title = “{ $name }” ya existe
replace-text = Al guardar se reemplaza el archivo existente.
replace-confirm = Reemplazar
recovered-hint = Recto se cerró de forma inesperada. Los cambios sin guardar se han recuperado.

sidebar-show = Mostrar barra lateral
sidebar-hide = Ocultar barra lateral
sidebar-pages = Páginas
sidebar-contents = Índice
sidebar-contents-empty = Este documento no tiene índice.
sidebar-annotations = Anotaciones
sidebar-expand = Expandir
sidebar-collapse = Contraer

page-label = Página { $number }
page-position = Página { $number } de { $count }
page-position-short = { $number } de { $count }
page-position-named = { $name } ({ $number } de { $count })
page-count =
    { $count ->
        [one] { $count } página
       *[other] { $count } páginas
    }
page-go-to = Ir a la página…
page-number = Número de página
page-number-invalid = Introducir un número del 1 al { $count }.
page-go = Ir
page-next = Página siguiente
page-previous = Página anterior
page-first = Primera página
page-last = Última página
page-back = Vista anterior
page-forward = Vista siguiente
page-in-document = Posición en el documento

view-zoom = Zoom
view-zoom-in = Ampliar
view-zoom-out = Reducir
view-fit-width = Ajustar al ancho
view-fit-page = Ajustar a la página
view-actual-size = Tamaño real
view-layout = Disposición de páginas
view-single-page = Una página
view-continuous = Desplazamiento continuo
view-two-pages = Dos páginas
view-two-pages-cover = Dos páginas con portada
view-rotate-right = Girar a la derecha
view-rotate-left = Girar a la izquierda
view-dark-pages = Páginas oscuras
view-full-screen = Pantalla completa
view-leave-full-screen = Salir de pantalla completa
view-presentation = Presentación
view-end-presentation = Terminar presentación
view-hide-controls = Ocultar controles
view-show-controls = Mostrar controles
view-controls-hidden = { $key } vuelve a mostrar los controles
view-black-screen = Pantalla en negro

search-open = Buscar
search-field = Buscar en el documento
search-close = Cerrar búsqueda
search-clear = Borrar búsqueda
search-position = { $number } de { $count }
search-count =
    { $count ->
        [one] { $count } resultado
       *[other] { $count } resultados
    }
search-count-limit = Más de { $count } resultados
search-none = Sin resultados
search-running = Buscando…
search-reading = { $number } de { $count } páginas leídas
search-similar = Escritura similar
search-next = Resultado siguiente
search-previous = Resultado anterior
search-options = Opciones de búsqueda
search-match-case = Distinguir mayúsculas
search-whole-words = Palabras completas
search-no-text = No se puede buscar en este documento porque no contiene texto. Probablemente esté escaneado.

text-copy = Copiar
text-select-all = Seleccionar todo
text-copied = Copiado
text-search-selection = Buscar la selección

link-title = ¿Abrir esta dirección web?
link-hint = La dirección procede del documento. Abrirla solo si parece de confianza.
link-open = Abrir en el navegador
link-copy = Copiar dirección
link-mail-title = ¿Escribir a esta dirección de correo?
link-mail-open = Escribir correo
link-to-page = Ir a la página { $number }
link-blocked = Este enlace inicia un programa o abre otro archivo. Recto no abre este tipo de enlaces.
link-broken = Este enlace no lleva a ninguna parte. Su destino no está en el documento.

annotate-start = Anotar
annotate-done = Listo
annotate-tools = Herramientas de anotación
annotate-select = Seleccionar
annotate-highlight = Resaltar
annotate-underline = Subrayar
annotate-strike-out = Tachar
annotate-squiggly = Subrayado ondulado
annotate-draw = Dibujar
annotate-text = Texto
annotate-note = Nota
annotate-signature = Firma
annotate-picture = Imagen
annotate-color = Color
annotate-more-colors = Más colores
annotate-thickness = Grosor
annotate-thin = Fino
annotate-medium = Medio
annotate-thick = Grueso
annotate-opacity = Opacidad
annotate-text-size = Tamaño del texto
annotate-font = Tipo de letra
annotate-font-sans = Sin serifa
annotate-font-serif = Con serifa
annotate-font-mono = Monoespaciada
annotate-alignment = Alineación
annotate-align-left = Alinear a la izquierda
annotate-align-center = Centrar
annotate-align-right = Alinear a la derecha
annotate-smaller-text = Texto más pequeño
annotate-larger-text = Texto más grande
annotate-missing-characters = Estos caracteres no se pueden mostrar aquí: { $characters }

edit-undo = Deshacer
edit-redo = Rehacer
edit-delete = Eliminar
edit-refused-page = Esta página no se puede modificar.
edit-refused-annotation = Esta anotación está protegida y no se puede modificar.
edit-cut = Cortar
edit-paste = Pegar

color-yellow = Amarillo
color-green = Verde
color-blue = Azul
color-pink = Rosa
color-red = Rojo
color-orange = Naranja
color-purple = Morado
color-black = Negro
color-gray = Gris
color-white = Blanco

note-placeholder = Escribir una nota
note-add = Añadir nota
note-edit = Editar nota
note-show = Mostrar nota
note-empty = Sin texto
note-reply-by = Respuesta de { $author }
note-by = { $author }, { $date }
note-author-unknown = Autor desconocido

list-title = Anotaciones
list-empty = Aún no hay anotaciones
list-empty-hint = Aquí aparecen los resaltados, los dibujos y las notas.
list-count =
    { $count ->
        [one] { $count } anotación
       *[other] { $count } anotaciones
    }
list-highlight = Resaltado
list-underline = Subrayado
list-strike-out = Tachado
list-squiggly = Subrayado ondulado
list-drawing = Dibujo
list-text = Texto
list-note = Nota
list-picture = Imagen
list-signature = Firma
list-other = Otra anotación
list-deleted =
    { $count ->
        [one] { $count } anotación eliminada
       *[other] { $count } anotaciones eliminadas
    }

signature-new = Nueva firma
signature-draw = Dibujar
signature-type = Escribir
signature-picture = Imagen
signature-draw-hint = Firmar aquí
signature-type-hint = Escribir el nombre
signature-clear = Borrar
signature-place = Insertar
signature-remember = Conservar para la próxima vez
signature-forget = Eliminar firma
signature-is-picture = Solo se añade una imagen de la firma. No es una firma digital.

picture-choose = Elegir imagen…
picture-too-large = La imagen es demasiado grande. Elegir una más pequeña.
picture-unreadable = No se puede leer la imagen. Se admiten archivos PNG y JPEG.

form-text-field = Campo de texto
form-check-box = Casilla de verificación
form-option = Botón de opción
form-list = Lista
form-menu = Menú desplegable
form-button = Botón
form-signature-field = Campo de firma
form-unnamed-field = Campo sin nombre
form-required = Obligatorio
form-required-missing =
    { $count ->
        [one] { $count } campo obligatorio está vacío
       *[other] { $count } campos obligatorios están vacíos
    }
form-show-missing = Mostrar campo
form-locked = Este campo no se puede modificar.
form-length =
    { $count ->
        [one] Máximo { $count } carácter
       *[other] Máximo { $count } caracteres
    }
form-choose = Elegir
form-show-fields = Resaltar los campos del formulario
form-reset = Restablecer formulario…
form-reset-title = ¿Borrar todos los datos de este formulario?
form-reset-text = Los campos vuelven a sus valores originales.
form-unsupported-title = Este formulario no se puede rellenar aquí
form-unsupported-text = Usa XFA, un formato que Recto no admite.
form-calculated = Los campos calculados no se actualizan. Comprobar los totales.
form-script-button = Este botón ejecuta un script. Recto no ejecuta scripts.
form-signature-unsupported = Recto no puede firmar digitalmente.
form-button-inactive = Los botones de los formularios no tienen función en Recto.

password-title = “{ $name }” está protegido
password-text = Se necesita la contraseña para abrir el documento.
password-field = Contraseña
password-open = Abrir
password-wrong = Contraseña incorrecta. Comprobar mayúsculas y minúsculas.
password-show = Mostrar contraseña
password-hide = Ocultar contraseña

open-failed-title = No se puede abrir “{ $name }”
open-failed-damaged = El archivo está dañado. Una copia nueva puede solucionarlo.
open-failed-not-pdf = El archivo no es un PDF.
open-failed-empty = El archivo está vacío. Una copia nueva puede solucionarlo.
open-failed-encryption = El archivo usa un tipo de cifrado que Recto no admite.
open-failed-too-demanding = El archivo necesita demasiada memoria o demasiado tiempo para abrirse.
open-failed-missing = El archivo ya no existe o se ha movido.
open-failed-permission = No hay permiso para leer el archivo.
open-failed-other = No se puede leer el archivo: { $reason }
open-running = Abriendo…

draw-failed-title = No se puede mostrar esta página
draw-failed-damaged = La página está dañada.
draw-failed-slow = La página ha tardado demasiado en mostrarse.
draw-failed-memory = La página necesita demasiada memoria.
draw-running = Dibujando la página…

start-failed-title = Recto no puede abrir ninguna ventana
start-failed-drivers = Es posible que falten los controladores gráficos de este equipo o que estén dañados.

save-failed-title = “{ $name }” no se ha guardado
save-failed-read-only = El archivo es de solo lectura. Guardarlo con otro nombre.
save-failed-folder = En esta carpeta no se pueden crear archivos. Elegir otra.
save-failed-space = No hay suficiente espacio en el disco. Liberar espacio o elegir otra ubicación.
save-failed-damaged = El archivo está demasiado dañado para guardar cambios en él.
save-failed-encryption = Este tipo de cifrado no permite guardar cambios.
save-failed-other = No se puede escribir el archivo: { $reason }

signed-title = Este documento está firmado digitalmente
signed-text = Si se guardan cambios, la firma deja de ser válida. Una copia deja intacto el documento firmado.
signed-text-later-change = La firma sigue siendo válida, pero el documento consta como modificado después de firmarse. Una copia deja intacto el documento firmado.
restricted-hint = El autor no ha previsto cambios en este documento. Aun así, son posibles.
signed-save-copy = Guardar una copia…
signed-save-anyway = Guardar de todos modos

print-open = Imprimir…
print-start = Imprimir
print-printer = Impresora
print-no-printer = No se ha encontrado ninguna impresora
print-copies = Copias
print-pages = Páginas
print-all-pages = Todas las páginas
print-current-page = Página actual
print-range = Intervalo de páginas
print-range-example = Por ejemplo, 1-5, 8
print-range-invalid = Indicar las páginas así: 1-5, 8.
print-paper = Tamaño del papel
print-orientation = Orientación
print-portrait = Vertical
print-landscape = Horizontal
print-scale = Escala
print-fit-paper = Ajustar al papel
print-double-sided = Doble cara
print-grayscale = Blanco y negro
print-annotations = Imprimir anotaciones
print-progress = Imprimiendo la página { $number } de { $count }
print-done = Enviado a la impresora
print-failed = No se ha podido imprimir: { $reason }
print-automatic = Automática
print-pages-all = Todas
print-pages-current = Actual
print-pages-range = Intervalo
print-borderless = Sin bordes
print-searching = Buscando impresoras…
print-connecting = Conectando…
print-waiting = Esperando el cuadro de impresión
print-restricted-hint = El autor no ha previsto que se imprima este documento. Aun así, es posible.
print-unprotected-hint = La contraseña no protege las páginas impresas ni la copia que el servicio de impresión conserva durante un tiempo.
print-saved-unprotected = La contraseña no protege este archivo.
print-range-beyond =
    { $count ->
        [one] El documento solo tiene { $count } página.
       *[other] El documento solo tiene { $count } páginas.
    }
print-sheet = Hoja { $number } de { $count }
print-previous-sheet = Hoja anterior
print-next-sheet = Hoja siguiente
print-fewer-copies = Menos copias
print-more-copies = Más copias
print-smaller = Reducir
print-larger = Ampliar
print-printer-paused = La impresora está en pausa. Imprimirá cuando se reanude.
print-problem-no-service = El servicio de impresión de este equipo no está en marcha.
print-problem-gone = La impresora ya no está disponible.
print-problem-refuses = La impresora no acepta documentos en este momento.
print-problem-sign-in = La impresora pide un nombre de usuario y una contraseña.
print-problem-format = La impresora no puede imprimir este tipo de documento.
print-problem-connection = Se ha perdido la conexión con el servicio de impresión.
print-problem-page = La página { $number } no se puede dibujar.

settings-title = Ajustes
settings-open = Ajustes…
settings-general = General
settings-reading = Lectura
settings-language = Idioma
settings-language-system = Idioma del sistema
settings-appearance = Apariencia
settings-appearance-system = Sistema
settings-appearance-light = Claro
settings-appearance-dark = Oscuro
settings-glass = Efecto de cristal
settings-glass-clear = Transparente
settings-glass-frosted = Esmerilado
settings-reduce-motion = Reducir movimiento
settings-reduce-motion-hint = Sustituye los movimientos por fundidos suaves.
settings-reopen = Volver a abrir los últimos documentos
settings-reopen-hint = Cada documento se abre donde se dejó de leer.
settings-default-zoom = Zoom predeterminado
settings-default-layout = Disposición predeterminada
settings-dark-pages = Páginas oscuras en modo oscuro
settings-author = Nombre en las anotaciones
settings-recognition = Reconocer texto en imágenes
settings-recognition-hint = Permite buscar en documentos escaneados y manuscritos. Todo se queda en este equipo.
settings-recognition-forget = Borrar el texto reconocido
settings-recognition-forgotten = Se ha borrado el texto reconocido, los documentos no han cambiado
settings-recognition-not-forgotten = No se ha borrado el texto reconocido: { $reason }
settings-restore = Restaurar valores predeterminados
settings-failed = No se han guardado los ajustes: { $reason }
settings-author-none = Sin nombre

shortcuts-title = Atajos de teclado
shortcuts-files = Archivos y ventanas
shortcuts-reading = Lectura
shortcuts-search = Búsqueda
shortcuts-annotating = Anotaciones

key-control = Ctrl
key-shift = Mayús
key-alt = Alt
key-escape = Esc
key-enter = Intro
key-space = Espacio
key-tab = Tab
key-delete = Supr
key-backspace = Retroceso
key-home = Inicio
key-end = Fin
key-page-up = Re Pág
key-page-down = Av Pág

info-title = Información del documento
info-open = Información del documento…
info-file = Archivo
info-folder = Carpeta
info-size = Tamaño
info-page-size = Tamaño de página
info-page-dimensions = { $width } × { $height } mm
info-document-title = Título
info-author = Autor
info-subject = Asunto
info-keywords = Palabras clave
info-created = Creado
info-modified = Modificado
info-program = Creado con
info-producer = PDF generado por
info-version = Versión de PDF
info-encryption = Cifrado
info-encryption-none = Ninguno
info-encryption-password = Protegido con contraseña
info-signature = Firma digital
info-signature-none = Ninguna
info-signature-present = Presente
info-unknown = Sin especificar

about-title = Acerca de Recto
about-version = Versión { $version }
about-tagline = Un visor de PDF rápido
about-license = Software libre con licencia GNU GPL 3 o posterior, sin garantía
about-components = Componentes de código abierto
about-source = Código fuente
about-report = Informar de un problema
about-translate = Ayudar a traducir
about-copy-details = Copiar los datos de la versión
