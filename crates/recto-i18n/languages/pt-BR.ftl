language-name = Português (Brasil)
language-plural-one = i = 0..1
language-decimal = {","}
language-group = {"."}
language-group-from = 1000
language-percent = { $value }%
language-month =
    { $month ->
        [1] jan.
        [2] fev.
        [3] mar.
        [4] abr.
        [5] mai.
        [6] jun.
        [7] jul.
        [8] ago.
        [9] set.
        [10] out.
        [11] nov.
       *[12] dez.
    }
language-date = { $day } de { $month } de { $year }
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
common-close = Fechar
common-continue = Continuar
common-back = Voltar
common-retry = Tentar novamente
common-reset = Redefinir
common-more = Mais
common-on = Ativado
common-off = Desativado

window-toolbar = Barra de ferramentas
window-minimize = Minimizar
window-maximize = Maximizar
window-restore = Restaurar
window-close = Fechar

menu-file = Arquivo
menu-edit = Editar
menu-view = Visualizar
menu-go = Ir
menu-window = Janela
menu-help = Ajuda
menu-services = Serviços
menu-hide-app = Ocultar Recto
menu-hide-others = Ocultar outros
menu-show-all = Mostrar tudo
menu-minimize = Minimizar
menu-quit = Encerrar Recto

file-open = Abrir…
file-open-recent = Abrir recente
file-recent-empty = Nenhum documento recente
file-recent-clear = Limpar lista
file-new-window = Nova janela
file-show-in-folder = Mostrar na pasta
file-close-tab = Fechar aba
file-close-other-tabs = Fechar outras abas
file-close-window = Fechar janela
file-reopen-tab = Reabrir aba fechada
file-next-tab = Próxima aba
file-previous-tab = Aba anterior
file-tabs = Documentos abertos
file-save = Salvar
file-save-as = Salvar como…
file-save-copy = Salvar uma cópia…
file-saved = Salvo
file-saved-as = Salvo como “{ $name }”
file-edited = Editado
file-read-only = Somente leitura
file-untitled = Sem título
file-copy-suffix = { $name } (cópia)
file-kind-pdf = Documentos PDF
file-kind-image = Imagens
file-kind-all = Todos os arquivos
file-recent-forget = Remover da lista

welcome-title = Abrir um PDF
welcome-hint = Arraste um arquivo para cá ou escolha um.
welcome-choose = Escolher arquivo…
welcome-recent = Abertos recentemente
welcome-drop = Solte para abrir
welcome-drop-unsupported = Só é possível abrir arquivos PDF

unsaved-title = Salvar as alterações em “{ $name }”?
unsaved-title-several =
    { $count ->
        [one] Salvar as alterações em { $count } documento?
       *[other] Salvar as alterações em { $count } documentos?
    }
unsaved-text = Se não forem salvas, as alterações serão perdidas.
unsaved-save = Salvar
unsaved-save-all = Salvar tudo
unsaved-discard = Não salvar

changed-title = “{ $name }” foi alterado por outro programa
changed-text = Esta janela também tem alterações não salvas. Elas serão perdidas ao recarregar o arquivo.
changed-reload = Recarregar
changed-keep = Manter a versão aberta
changed-reloaded = Documento recarregado
changed-overwrite = Substituir
changed-save-text = Ao substituir, a outra versão é perdida.
changed-missing-title = “{ $name }” foi movido ou excluído
changed-missing-text = O documento continua aberto. Ao salvar, o arquivo é criado novamente.

replace-title = “{ $name }” já existe
replace-text = Ao salvar, o arquivo existente é substituído.
replace-confirm = Substituir
recovered-hint = O Recto foi fechado inesperadamente. As alterações não salvas foram recuperadas.

sidebar-show = Mostrar barra lateral
sidebar-hide = Ocultar barra lateral
sidebar-pages = Páginas
sidebar-contents = Sumário
sidebar-contents-empty = Este documento não tem sumário.
sidebar-annotations = Anotações
sidebar-expand = Expandir
sidebar-collapse = Recolher

page-label = Página { $number }
page-position = Página { $number } de { $count }
page-position-short = { $number } de { $count }
page-position-named = { $name } ({ $number } de { $count })
page-count =
    { $count ->
        [one] { $count } página
       *[other] { $count } páginas
    }
page-go-to = Ir para a página…
page-number = Número da página
page-number-invalid = Digite um número de 1 a { $count }.
page-go = Ir
page-next = Próxima página
page-previous = Página anterior
page-first = Primeira página
page-last = Última página
page-back = Visualização anterior
page-forward = Próxima visualização
page-in-document = Posição no documento

view-zoom = Zoom
view-zoom-in = Aumentar zoom
view-zoom-out = Diminuir zoom
view-fit-width = Ajustar à largura
view-fit-page = Ajustar à página
view-actual-size = Tamanho real
view-layout = Layout das páginas
view-single-page = Uma página
view-continuous = Rolagem contínua
view-two-pages = Duas páginas
view-two-pages-cover = Duas páginas com capa
view-rotate-right = Girar para a direita
view-rotate-left = Girar para a esquerda
view-dark-pages = Páginas escuras
view-full-screen = Tela cheia
view-leave-full-screen = Sair da tela cheia
view-presentation = Apresentação
view-end-presentation = Encerrar apresentação
view-hide-controls = Ocultar controles
view-show-controls = Mostrar controles
view-controls-hidden = Pressione { $key } para mostrar os controles novamente
view-black-screen = Tela preta

search-open = Buscar
search-field = Buscar no documento
search-close = Fechar busca
search-clear = Limpar busca
search-position = { $number } de { $count }
search-count =
    { $count ->
        [one] { $count } resultado
       *[other] { $count } resultados
    }
search-count-limit = Mais de { $count } resultados
search-none = Nenhum resultado
search-running = Buscando…
search-reading = { $number } de { $count } páginas lidas
search-similar = Grafia semelhante
search-next = Próximo resultado
search-previous = Resultado anterior
search-options = Opções de busca
search-match-case = Diferenciar maiúsculas
search-whole-words = Palavras inteiras
search-no-text = Este documento não tem texto pesquisável. Provavelmente é uma digitalização.

text-copy = Copiar
text-select-all = Selecionar tudo
text-copied = Copiado
text-search-selection = Buscar seleção

link-title = Abrir este endereço da web?
link-hint = O endereço vem do documento. Abra somente se ele parecer confiável.
link-open = Abrir no navegador
link-copy = Copiar endereço
link-mail-title = Escrever para este endereço de e-mail?
link-mail-open = Escrever e-mail
link-to-page = Ir para a página { $number }
link-blocked = Este link inicia um programa ou abre outro arquivo. O Recto não abre links desse tipo.
link-broken = Este link não leva a lugar nenhum. O destino não está no documento.

annotate-start = Anotar
annotate-done = Concluir
annotate-tools = Ferramentas de anotação
annotate-select = Selecionar
annotate-highlight = Destacar
annotate-underline = Sublinhar
annotate-strike-out = Riscar
annotate-squiggly = Sublinhado ondulado
annotate-draw = Desenhar
annotate-text = Texto
annotate-note = Nota
annotate-signature = Assinatura
annotate-picture = Imagem
annotate-color = Cor
annotate-more-colors = Mais cores
annotate-thickness = Espessura
annotate-thin = Fina
annotate-medium = Média
annotate-thick = Grossa
annotate-opacity = Opacidade
annotate-text-size = Tamanho do texto
annotate-font = Fonte
annotate-font-sans = Sem serifa
annotate-font-serif = Com serifa
annotate-font-mono = Monoespaçada
annotate-alignment = Alinhamento
annotate-align-left = Alinhar à esquerda
annotate-align-center = Centralizar
annotate-align-right = Alinhar à direita
annotate-smaller-text = Texto menor
annotate-larger-text = Texto maior
annotate-missing-characters = Estes caracteres não podem ser exibidos aqui: { $characters }

edit-undo = Desfazer
edit-redo = Refazer
edit-delete = Excluir
edit-refused-page = Esta página não pode ser alterada.
edit-refused-annotation = Esta anotação está protegida e não pode ser alterada.
edit-cut = Recortar
edit-paste = Colar

color-yellow = Amarelo
color-green = Verde
color-blue = Azul
color-pink = Rosa
color-red = Vermelho
color-orange = Laranja
color-purple = Roxo
color-black = Preto
color-gray = Cinza
color-white = Branco

note-placeholder = Escreva uma nota
note-add = Adicionar nota
note-edit = Editar nota
note-show = Mostrar nota
note-empty = Sem texto
note-reply-by = Resposta de { $author }
note-by = { $author }, { $date }
note-author-unknown = Autor desconhecido

list-title = Anotações
list-empty = Ainda não há anotações
list-empty-hint = Destaques, desenhos e notas aparecem aqui.
list-count =
    { $count ->
        [one] { $count } anotação
       *[other] { $count } anotações
    }
list-highlight = Destaque
list-underline = Sublinhado
list-strike-out = Texto riscado
list-squiggly = Sublinhado ondulado
list-drawing = Desenho
list-text = Texto
list-note = Nota
list-picture = Imagem
list-signature = Assinatura
list-other = Outra anotação
list-deleted =
    { $count ->
        [one] { $count } anotação excluída
       *[other] { $count } anotações excluídas
    }

signature-new = Nova assinatura
signature-draw = Desenhar
signature-type = Digitar
signature-picture = Imagem
signature-draw-hint = Assine aqui
signature-type-hint = Digite seu nome
signature-clear = Limpar
signature-place = Inserir
signature-remember = Guardar para a próxima vez
signature-forget = Remover assinatura
signature-is-picture = Só uma imagem da assinatura é adicionada. Isso não é uma assinatura digital.

picture-choose = Escolher imagem…
picture-too-large = A imagem é grande demais. Escolha uma menor.
picture-unreadable = Não é possível ler a imagem. Use um arquivo PNG ou JPEG.

form-text-field = Campo de texto
form-check-box = Caixa de seleção
form-option = Botão de opção
form-list = Lista
form-menu = Menu suspenso
form-button = Botão
form-signature-field = Campo de assinatura
form-unnamed-field = Campo sem nome
form-required = Obrigatório
form-required-missing =
    { $count ->
        [one] { $count } campo obrigatório está vazio
       *[other] { $count } campos obrigatórios estão vazios
    }
form-show-missing = Mostrar campo
form-locked = Este campo não pode ser alterado.
form-length =
    { $count ->
        [one] No máximo { $count } caractere
       *[other] No máximo { $count } caracteres
    }
form-choose = Escolher
form-show-fields = Destacar campos do formulário
form-reset = Redefinir formulário…
form-reset-title = Apagar tudo o que foi preenchido neste formulário?
form-reset-text = Os campos voltam aos valores originais.
form-unsupported-title = Este formulário não pode ser preenchido aqui
form-unsupported-text = Ele usa XFA, um formato não compatível com o Recto.
form-calculated = Os campos calculados não são atualizados. Confira os totais.
form-script-button = Este botão executa um script. O Recto não executa scripts.
form-signature-unsupported = O Recto não faz assinaturas digitais.
form-button-inactive = Os botões de formulários não têm função no Recto.

password-title = “{ $name }” está protegido
password-text = Digite a senha para abrir o documento.
password-field = Senha
password-open = Abrir
password-wrong = Senha incorreta. Confira maiúsculas e minúsculas.
password-show = Mostrar senha
password-hide = Ocultar senha

open-failed-title = Não é possível abrir “{ $name }”
open-failed-damaged = O arquivo está danificado. Uma nova cópia pode resolver.
open-failed-not-pdf = O arquivo não é um PDF.
open-failed-empty = O arquivo está vazio. Uma nova cópia pode resolver.
open-failed-encryption = O arquivo usa um tipo de criptografia não compatível com o Recto.
open-failed-too-demanding = O arquivo exige memória ou tempo demais para abrir.
open-failed-missing = O arquivo não existe mais ou foi movido.
open-failed-permission = Falta permissão para ler o arquivo.
open-failed-other = Não é possível ler o arquivo: { $reason }
open-running = Abrindo…

draw-failed-title = Não é possível exibir esta página
draw-failed-damaged = A página está danificada.
draw-failed-slow = A página demorou demais para ser exibida.
draw-failed-memory = A página exige memória demais.
draw-running = Desenhando a página…

start-failed-title = O Recto não consegue abrir uma janela
start-failed-drivers = Os drivers gráficos deste computador podem estar ausentes ou danificados.

save-failed-title = “{ $name }” não foi salvo
save-failed-read-only = O arquivo é somente leitura. Salve com outro nome.
save-failed-folder = Não é possível criar arquivos nesta pasta. Escolha outra.
save-failed-space = Não há espaço suficiente no disco. Libere espaço ou escolha outro local.
save-failed-damaged = O arquivo está danificado demais para receber alterações.
save-failed-encryption = Este tipo de criptografia não permite salvar alterações.
save-failed-other = Não é possível salvar o arquivo: { $reason }

signed-title = Este documento está assinado digitalmente
signed-text = Salvar alterações invalida a assinatura. Se for salva uma cópia, o documento assinado não muda.
signed-text-later-change = A assinatura continua válida, mas o documento passa a constar como alterado depois de assinado. Se for salva uma cópia, o documento assinado não muda.
restricted-hint = O autor não previu alterações neste documento. Mesmo assim, elas são possíveis.
signed-save-copy = Salvar uma cópia…
signed-save-anyway = Salvar mesmo assim

print-open = Imprimir…
print-start = Imprimir
print-printer = Impressora
print-no-printer = Nenhuma impressora encontrada
print-copies = Cópias
print-pages = Páginas
print-all-pages = Todas as páginas
print-current-page = Página atual
print-range = Intervalo de páginas
print-range-example = Por exemplo: 1-5, 8
print-range-invalid = Informe as páginas assim: 1-5, 8.
print-paper = Tamanho do papel
print-orientation = Orientação
print-portrait = Retrato
print-landscape = Paisagem
print-scale = Escala
print-fit-paper = Ajustar ao papel
print-double-sided = Frente e verso
print-grayscale = Preto e branco
print-annotations = Imprimir anotações
print-progress = Imprimindo a página { $number } de { $count }
print-done = Enviado para a impressora
print-failed = Falha ao imprimir: { $reason }
print-automatic = Automática
print-pages-all = Todas
print-pages-current = Atual
print-pages-range = Intervalo
print-borderless = Sem margens
print-searching = Procurando impressoras…
print-connecting = Conectando…
print-waiting = Aguardando a janela de impressão
print-restricted-hint = O autor não previu a impressão deste documento. Mesmo assim, ela é possível.
print-unprotected-hint = A senha não protege as páginas impressas nem a cópia que o serviço de impressão guarda por algum tempo.
print-saved-unprotected = A senha não protege este arquivo.
print-range-beyond =
    { $count ->
        [one] O documento só tem { $count } página.
       *[other] O documento só tem { $count } páginas.
    }
print-sheet = Folha { $number } de { $count }
print-previous-sheet = Folha anterior
print-next-sheet = Próxima folha
print-fewer-copies = Menos cópias
print-more-copies = Mais cópias
print-smaller = Reduzir
print-larger = Ampliar
print-printer-paused = A impressora está em pausa. Ela vai imprimir quando for retomada.
print-problem-no-service = O serviço de impressão deste computador não está em execução.
print-problem-gone = A impressora não está mais disponível.
print-problem-refuses = A impressora não aceita documentos no momento.
print-problem-sign-in = A impressora pede um nome de usuário e uma senha.
print-problem-format = A impressora não consegue imprimir este tipo de documento.
print-problem-connection = A conexão com o serviço de impressão foi perdida.
print-problem-page = Não é possível desenhar a página { $number }.

settings-title = Configurações
settings-open = Configurações…
settings-general = Geral
settings-reading = Leitura
settings-language = Idioma
settings-language-system = Idioma do sistema
settings-appearance = Aparência
settings-appearance-system = Sistema
settings-appearance-light = Clara
settings-appearance-dark = Escura
settings-glass = Efeito de vidro
settings-glass-clear = Transparente
settings-glass-frosted = Fosco
settings-reduce-motion = Reduzir movimento
settings-reduce-motion-hint = Substitui os movimentos por transições suaves.
settings-reopen = Reabrir os últimos documentos
settings-reopen-hint = Cada documento abre no ponto em que a leitura parou.
settings-default-zoom = Zoom padrão
settings-default-layout = Layout padrão
settings-dark-pages = Páginas escuras no modo escuro
settings-author = Nome nas anotações
settings-recognition = Reconhecer texto em imagens
settings-recognition-hint = Permite buscar em digitalizações e textos manuscritos. Tudo fica neste computador.
settings-recognition-forget = Excluir texto reconhecido
settings-recognition-forgotten = O texto reconhecido foi excluído, os documentos não mudaram
settings-recognition-not-forgotten = O texto reconhecido não foi excluído: { $reason }
settings-restore = Restaurar padrões
settings-failed = As configurações não foram salvas: { $reason }
settings-author-none = Sem nome

shortcuts-title = Atalhos de teclado
shortcuts-files = Arquivos e janelas
shortcuts-reading = Leitura
shortcuts-search = Busca
shortcuts-annotating = Anotações

key-control = Ctrl
key-shift = Shift
key-alt = Alt
key-escape = Esc
key-enter = Enter
key-space = Espaço
key-tab = Tab
key-delete = Delete
key-backspace = Backspace
key-home = Home
key-end = End
key-page-up = Page Up
key-page-down = Page Down

info-title = Informações do documento
info-open = Informações do documento…
info-file = Arquivo
info-folder = Pasta
info-size = Tamanho
info-page-size = Tamanho da página
info-page-dimensions = { $width } × { $height } mm
info-document-title = Título
info-author = Autor
info-subject = Assunto
info-keywords = Palavras-chave
info-created = Criado em
info-modified = Modificado em
info-program = Criado com
info-producer = PDF gerado por
info-version = Versão do PDF
info-encryption = Criptografia
info-encryption-none = Nenhuma
info-encryption-password = Protegido por senha
info-signature = Assinatura digital
info-signature-none = Não
info-signature-present = Sim
info-unknown = Não informado

about-title = Sobre o Recto
about-version = Versão { $version }
about-tagline = Um leitor de PDF rápido
about-license = Software livre sob a licença GNU GPL 3 ou posterior, sem garantia
about-components = Componentes de código aberto
about-source = Código-fonte
about-report = Relatar um problema
about-translate = Ajudar na tradução
about-copy-details = Copiar detalhes da versão
