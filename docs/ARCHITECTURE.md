# Arquitetura do Folium
 
App de notas local para Linux (GTK4/Libadwaita), escrito em Rust. Clique na seta de um arquivo para ver os detalhes.
 
## Visão geral
 
| Crate | Papel | Depende de GTK? |
| --- | --- | --- |
| `folium-core` | Modelos, configuração e gravação em disco | Não |
| `folium-ui` | Janela, editor, barra lateral, lixeira e configurações (binário `folium`) | Sim |
 
A dependência vai em um só sentido: `folium-ui` usa `folium-core`.
 
## Dados em disco
 
```text
<Documentos>/Folium/          cofre (no Linux em português, costuma ser ~/Documentos)
├── notes/<uuid>.json         uma nota por arquivo
├── folders.json              pastas virtuais, ligadas por parent_id
└── .trash/
    ├── <uuid>.json           notas excluídas
    └── folders.json          pastas excluídas
 
~/.config/folium/config.json  preferências
```
 
Mover uma nota muda só o `folder_id` dela. O arquivo continua em `notes/`.
 
## Fluxo de salvamento
 
```mermaid
flowchart LR
    A[Digitação] -->|após o atraso do autosave| C[save_active em window.rs]
    B[Sair da nota: flush_active_note] --> C
    C --> D[save_buffer_to_blocks]
    D --> E[Vault::update_note_content]
    E -->|só se algo mudou| F[notes/uuid.json]
```
 
Regras que precisam continuar valendo:
 
1. Chamar `flush_active_note` **antes** de trocar ou remover a nota ativa.
2. Não chamar `flush_active_note` com o `AppState` emprestado (`borrow`), senão o app entra em pânico.
3. O salvamento parte da cópia em disco, para não desfazer mudanças de pasta.
4. Nota na lixeira nunca é regravada em `notes/`.
 
## folium-core
 
<details>
<summary><code>src/lib.rs</code>: porta de entrada do crate</summary>
 
- Declara os módulos e reexporta os tipos principais.
 
</details>
 
<details>
<summary><code>src/error.rs</code>: erros do core</summary>
 
- `FoliumError`: `Io` (com o caminho), `Json`, `NoteNotFound` e `FolderNotFound`.
 
</details>
 
<details>
<summary><code>src/config.rs</code>: preferências do usuário</summary>
 
- `AppConfig`, `ShortcutsConfig`, `ThemeMode`, `SidebarSize`, `SortOrder`.
- Campos ausentes recebem o valor padrão, então configurações antigas continuam abrindo.
- Limites: autosave de 200 a 30000 ms; largura da barra lateral de 300 a 480.
 
</details>
 
<details>
<summary><code>src/models/mod.rs</code>: índice dos modelos</summary>
 
- Reexporta `Note`, `Folder`, `Block`, `Span`, `TableCell` e `TextAlign`.
 
</details>
 
<details>
<summary><code>src/models/note.rs</code>: documento de uma nota</summary>
 
- `Note`: id, título, pasta, datas, marcadores e `blocks`.
 
</details>
 
<details>
<summary><code>src/models/folder.rs</code>: pasta virtual</summary>
 
- `Folder`: id, nome, `parent_id`, cor, ordem e data de criação.
 
</details>
 
<details>
<summary><code>src/models/block.rs</code>: conteúdo formatado</summary>
 
- `Block`: parágrafo, listas, citação, código, divisor, tabela (`Table` com `TableCell`), título e imagem.
- `Span`: trecho de texto com um mesmo estilo.
- `Heading` existe só para notas antigas. O editor o converte em texto em negrito.
- `Image` é reservado: o editor ainda não o exibe nem o preserva.
 
</details>
 
<details>
<summary><code>src/storage/mod.rs</code>: leitura e escrita de JSON</summary>
 
- `write_json_atomic`: grava em `.tmp`, faz `fsync` e renomeia.
- `read_json`: lê e converte.
 
</details>
 
<details>
<summary><code>src/storage/vault.rs</code>: operações do cofre</summary>
 
- `Vault`: salvar, carregar, listar e mover notas.
- Criar, renomear, excluir e restaurar pastas, junto com o conteúdo.
- Lixeira: excluir, restaurar e apagar de vez.
- `update_note_content`: usado pelo salvamento do editor.
 
</details>
 
## folium-ui
 
<details>
<summary><code>src/main.rs</code>: início do programa</summary>
 
- Cria a `adw::Application` e chama `window::build_ui`.
- Usa o renderizador `cairo` se `GSK_RENDERER` não estiver definido.
 
</details>
 
<details>
<summary><code>src/window.rs</code>: monta a janela e liga tudo</summary>
 
- Cria as telas, as abas de notas abertas (voltando para `welcome` ao fechar ou excluir a última), a busca e a ordenação.
- Define `save_active`, a criação de notas e pastas e os atalhos globais.
- Abre sempre o cofre padrão; `vault_path` da configuração não é usado.
- A tela de boas-vindas existe, mas os botões dela não têm ação.
 
</details>
 
<details>
<summary><code>src/state.rs</code>: estado compartilhado da interface</summary>
 
- `AppState`: configuração, cofre, nota ativa, abas, seleção e área de transferência.
- `SidebarAction`: histórico de desfazer e refazer da barra lateral (incluindo exclusão em lote via `TrashBatch`).
- `flush_active_note` e `now_unix`.
 
</details>
 
<details>
<summary><code>src/buffer_adapter.rs</code>: ponte entre o editor e os blocos</summary>
 
- `load_blocks_into_buffer` e `save_buffer_to_blocks`.
- Estilos são `TextTag`s com nomes como `bold`, `size:18`, `fg:#rrggbb` e `link:url`.
- Listas são prefixos no texto (`• `, `1. `, `☐ `). Número só vira lista se seguir a sequência a partir de 1.
- Alinhamento, links automáticos, divisor, tabela (`block:table`) e copiar/colar formatado.
- Mantém `SHARED_RICH_CLIPBOARD` para copiar/colar blocos ricos (incluindo tabelas) entre células e editor.
 
</details>
 
<details>
<summary><code>src/buffer_adapter/table.rs</code>: tabelas interativas</summary>
 
- Grade GTK4 (`Grid`) embutida em `TextChildAnchor` com tag `block:table`.
- `LIVE_TABLES` mantém o estado vivo das células indexado pela âncora — **não remover** a entrada em `cut`/`delete` de âncora, senão `Ctrl+Z` restaura a tabela vazia.
- Seleção múltipla de células (clique com atraso de 250ms, `Ctrl`/clique, `Shift`+clique/setas), navegação por teclado e largura automática por célula.
- Menu de 3 pontos (`PopoverMenu` em pilha com `.folium-menu`): adicionar/remover linha/coluna, copiar, recortar e excluir tabela.
- `set_language` sincroniza as traduções do menu com o idioma configurado em `window.rs`.
- **Sincronização de formatação**: `notify_cell_format_changed` atualiza `ACTIVE_CELL_FORMAT` e notifica a toolbar via `TABLE_ON_FORMAT_CHANGE` sempre que o cursor se move dentro da célula.
- **Proteção ao digitar e colar**: `IS_TYPING_IN_CELL` bloqueia `cursor_position_notify` durante o `idle_add_local_once` de `connect_insert_text` (evitando perda de estilo após o 1º caractere), e inserções multi-caractere (`char_len > 1`) são ignoradas para preservar tags de texto colado (ex.: sublinhado e cor).
- **Foco e seleção com mouse**: quando o `TextView` da célula já está focado (`tv_c.is_focus()`), cliques simples e arrastes pertencem apenas à seleção de texto — não roubam foco para o `Grid` nem disparam o timer de seleção de célula.
- **Scroll**: transições de foco (`focus_cell_at`, `wire_cell_nav`) usam `preserve_scroll_value` / `restore_scroll_value` para evitar saltos no `ScrolledWindow`.
- **Buffer ativo**: `active_buffer_or` expõe o `TextBuffer` da célula ativa para controles externos (como o seletor de cores).
 
</details>
 
<details>
<summary><code>src/shortcuts.rs</code>: atalhos de teclado</summary>
 
- Capturar, comparar, normalizar e detectar conflitos.
 
</details>
 
<details>
<summary><code>src/i18n.rs</code>: traduções</summary>
 
- `I18n::load` e `t(chave)`. Se a chave não existir, mostra a própria chave.
 
</details>
 
<details>
<summary><code>locales/en.json e locales/pt-BR.json</code>: textos da interface</summary>
 
- Embutidos na compilação. Os dois precisam ter as mesmas chaves (há um teste para isso).
 
</details>
 
<details>
<summary><code>src/ui/mod.rs</code>: índice das telas</summary>
 
- Declara `editor`, `settings`, `settings_shortcuts`, `sidebar` e `trash`.
 
</details>
 
<details>
<summary><code>src/ui/sidebar.rs</code>: árvore de pastas e notas</summary>
 
- `populate_tree_level`: desenha a árvore, menus de contexto e arrastar e soltar.
- Copiar, colar, duplicar, desfazer e refazer.
- Renomear na própria linha (via `gtk4::Stack` dentro do `prefix_box`, mantendo guias, ícone e timestamp fixos) e janela de informações da nota.
 
</details>
 
<details>
<summary><code>src/ui/trash.rs</code>: tela da lixeira</summary>
 
- Lista, busca, ordenação e pré-visualização somente leitura.
- Restaurar ou apagar um item ou tudo, com confirmação para apagar.
 
</details>
 
<details>
<summary><code>src/ui/settings.rs</code>: tela de configurações</summary>
 
- Abas Geral, Aparência e Atalhos.
- Idioma, autosave, tema, tamanho e largura da barra lateral e informações do app.
 
</details>
 
<details>
<summary><code>src/ui/settings_shortcuts.rs</code>: aba de atalhos</summary>
 
- Captura um novo atalho, avisa sobre conflito e restaura os padrões.
- **Regra geral**: todo atalho exibido em tooltips, menus ou capturado no app deve vir de `ShortcutsConfig` (`config.json`), nunca fixo no código ou nas traduções.
 
</details>
 
<details>
<summary><code>src/ui/editor/mod.rs</code>: editor de texto</summary>
 
- `build_editor_view`: barra de formatação, área de texto, abas e barra inferior.
- Desfazer e refazer por cópias dos blocos (até 100).
- Autosave com atraso e salvamento ao fechar a janela.
- Conecta `table::set_on_change` ao histórico (`record_snapshot`) e `table::set_on_format_change` à toolbar, limpando `override_active_format` quando o cursor se move dentro de uma célula.
 
</details>
 
<details>
<summary><code>src/ui/editor/caret.rs</code>: cursor desenhado à mão</summary>
 
- Acompanha tamanho da fonte e zoom, pisca e mantém a linha visível.
- A cor é branca fixa.
 
</details>
 
<details>
<summary><code>src/ui/editor/color.rs</code>: cor do texto e do fundo</summary>
 
- Paleta, cores recentes e seletor personalizado.
- Roteia aplicar e limpar cor via `buffer_adapter::table::active_buffer_or(&buf)` para funcionar tanto no editor principal quanto em trechos selecionados dentro de células da tabela.
 
</details>
 
<details>
<summary><code>src/ui/editor/css.rs</code>: estilos visuais</summary>
 
- `install_editor_css`: página, barra lateral (três densidades), abas e menus padronizados (`.folium-menu` e `.folium-page-view popover.menu`, largura mínima `210px`, sem seta).
 
</details>
 
<details>
<summary><code>src/ui/editor/find.rs</code>: busca dentro da nota</summary>
 
- Destaca resultados e navega entre eles.
 
</details>
 
<details>
<summary><code>src/ui/editor/zoom.rs</code>: zoom da página</summary>
 
- De 50% a 250%, por botões, controle deslizante ou Ctrl + rolagem.
 
</details>
 
## Regras de atalhos e menus

- **Fonte única da verdade**: todo atalho (incluindo `Desfazer` e `Refazer`) é definido em `ShortcutsConfig` (`config.json`) e sincronizado nos tooltips/labels via `sync_shortcut_tooltips` (em `editor/mod.rs`).
- **Menus nativos**: popovers de contexto usam a classe global `.folium-menu` (estilo GNOME/Nautilus: submenus em pilha, largura mínima `210px`, borda `12px`, sem cor vermelha em ações reversíveis como *Mover para a lixeira*).

## Testes
 
<details>
<summary><code>folium-core/tests/vault_flow.rs</code>: fluxos completos do cofre</summary>
 
- Ciclo de vida de nota e pasta, e persistência da configuração.
 
</details>
 
<details>
<summary><code>folium-core/tests/vault_edges.rs</code>: casos de borda do cofre</summary>
 
- Lixeira, pastas, salvamento e arquivo corrompido.
 
</details>
 
<details>
<summary><code>folium-core/tests/config.rs</code>: configuração</summary>
 
- Padrões, arquivos antigos ou inválidos, limites e gravação atômica.
 
</details>
 
<details>
<summary><code>folium-ui/src/buffer_adapter/tests.rs</code>: editor e blocos</summary>
 
- Ida e volta de estilos e blocos, listas, links e copiar/colar.
 
</details>
 
<details>
<summary><code>folium-ui/src/shortcuts/tests.rs</code>: atalhos</summary>
 
- Captura, comparação e conflitos.
 
</details>
 
<details>
<summary><code>folium-ui/src/ui/sidebar/tests.rs</code>: barra lateral</summary>
 
- Mover, colar, duplicar, desfazer e funções auxiliares.
 
</details>
 
<details>
<summary><code>folium-ui/src/i18n.rs (módulo tests)</code>: traduções</summary>
 
- Chaves iguais nos dois idiomas e chave ausente.
 
</details>
 
## Rodando
 
```bash
cargo run
cargo test                 # parte dos testes usa GTK e precisa de sessão gráfica
cargo test -- --ignored    # bugs conhecidos; devem falhar até serem corrigidos
cargo clippy --all-targets -- -D warnings
```
 
Sem sessão gráfica (CI), use `xvfb-run -a cargo test`.
 
## Ainda sem teste automático
 
Janela, lixeira, configurações, menus e cliques.
 
## Como manter este arquivo
 
- Arquivo novo, renomeado ou removido: atualize o bloco `<details>` dele.
- Bug corrigido: retire o `#[ignore]` do teste e a linha da lista acima.
- Mudou como os dados são gravados: revise "Dados em disco" e "Fluxo de salvamento".
