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
 
- Reexporta `Note`, `Folder`, `Block`, `Span` e `TextAlign`.
 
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
 
- `Block`: parágrafo, listas, citação, código, divisor, título e imagem.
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
 
- Cria as telas, as abas de notas abertas, a busca e a ordenação.
- Define `save_active`, a criação de notas e pastas e os atalhos globais.
- Abre sempre o cofre padrão; `vault_path` da configuração não é usado.
- A tela de boas-vindas existe, mas os botões dela não têm ação.
 
</details>
 
<details>
<summary><code>src/state.rs</code>: estado compartilhado da interface</summary>
 
- `AppState`: configuração, cofre, nota ativa, abas, seleção e área de transferência.
- `SidebarAction`: histórico de desfazer e refazer da barra lateral.
- `flush_active_note` e `now_unix`.
 
</details>
 
<details>
<summary><code>src/buffer_adapter.rs</code>: ponte entre o editor e os blocos</summary>
 
- `load_blocks_into_buffer` e `save_buffer_to_blocks`.
- Estilos são `TextTag`s com nomes como `bold`, `size:18`, `fg:#rrggbb` e `link:url`.
- Listas são prefixos no texto (`• `, `1. `, `☐ `). Número só vira lista se seguir a sequência a partir de 1.
- Alinhamento, links automáticos, divisor e copiar/colar formatado.
 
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
- Renomear na própria linha e janela de informações da nota.
 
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
- Desfazer e refazer aparecem aqui, mas o editor usa teclas fixas.
 
</details>
 
<details>
<summary><code>src/ui/editor/mod.rs</code>: editor de texto</summary>
 
- `build_editor_view`: barra de formatação, área de texto, abas e barra inferior.
- Desfazer e refazer por cópias dos blocos (até 100).
- Autosave com atraso e salvamento ao fechar a janela.
 
</details>
 
<details>
<summary><code>src/ui/editor/caret.rs</code>: cursor desenhado à mão</summary>
 
- Acompanha tamanho da fonte e zoom, pisca e mantém a linha visível.
- A cor é branca fixa.
 
</details>
 
<details>
<summary><code>src/ui/editor/color.rs</code>: cor do texto e do fundo</summary>
 
- Paleta, cores recentes e seletor personalizado.
 
</details>
 
<details>
<summary><code>src/ui/editor/css.rs</code>: estilos visuais</summary>
 
- `install_editor_css`: página, barra lateral (três densidades) e abas.
 
</details>
 
<details>
<summary><code>src/ui/editor/find.rs</code>: busca dentro da nota</summary>
 
- Destaca resultados e navega entre eles.
 
</details>
 
<details>
<summary><code>src/ui/editor/zoom.rs</code>: zoom da página</summary>
 
- De 50% a 250%, por botões, controle deslizante ou Ctrl + rolagem.
 
</details>
 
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
 
## Bugs conhecidos com teste
 
- `casa. ` é tratado como item de lista por letras.
- Link digitado aos poucos abre o endereço incompleto.
- O conflito entre `Ctrl+-` e `Ctrl+minus` não é detectado.
- Desfazer não remove uma pasta colada.
- Uma nota corrompida faz a lista inteira falhar.
 
## Ainda sem teste automático
 
Janela, lixeira, configurações, menus e cliques.
 
## Como manter este arquivo
 
- Arquivo novo, renomeado ou removido: atualize o bloco `<details>` dele.
- Bug corrigido: retire o `#[ignore]` do teste e a linha da lista acima.
- Mudou como os dados são gravados: revise "Dados em disco" e "Fluxo de salvamento".
