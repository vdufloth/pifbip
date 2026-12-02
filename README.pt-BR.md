# pifbip — Put In Folder By Interactive Prompt

[English](README.md) · **Português (Brasil)**

Organização rápida de muitos arquivos quando não há padrão e você precisa decidir arquivo por arquivo.

O pifbip mostra cada arquivo de uma pasta de origem com uma prévia e pergunta para onde ele vai. Digite algumas letras e as pastas de destino existentes são filtradas enquanto você digita. Pressione Enter, o arquivo é movido e o próximo aparece. Origem e destino podem ser, cada um, uma pasta local **ou uma pasta em outra máquina via SSH**.

![Demonstração da interface gráfica do pifbip](https://raw.githubusercontent.com/vdufloth/pifbip/master/demo/gui-demo.gif)

O pifbip tem duas interfaces sobre um núcleo compartilhado (`pifbip-core`):

- **`pifbip-gui`**: uma janela de desktop escura em estilo 8-bit (feita com [iced](https://iced.rs)). Mostra a lista de arquivos, uma prévia em resolução total de imagens, vídeos, PDFs e textos, e um campo "mover para" usado só pelo teclado. Disponível em inglês e português do Brasil.
- **`pifbip-cli`**: o mesmo fluxo dentro do terminal, com prévias de imagem desenhadas no próprio terminal ([veja abaixo](#cli)).

## Instalação

### Download (interface gráfica)

Versões prontas do `pifbip-gui` são anexadas a cada [release no GitHub](https://github.com/vdufloth/pifbip/releases/latest). Defina `V` com a versão mostrada lá.

**Linux (x86_64)**

```bash
V=1.1.0  # x-release-please-version
base=https://github.com/vdufloth/pifbip/releases/download/v$V
curl -fLO "$base/pifbip-gui-v$V-linux-x86_64.tar.gz" -fLO "$base/pifbip-gui-v$V-linux-x86_64.tar.gz.sha256"
sha256sum -c "pifbip-gui-v$V-linux-x86_64.tar.gz.sha256"
tar xzf "pifbip-gui-v$V-linux-x86_64.tar.gz"
install -Dm755 "pifbip-gui-v$V-linux-x86_64/pifbip-gui" ~/.local/bin/pifbip-gui
```

Confira se `~/.local/bin` está no seu `PATH`. O binário roda em distribuições desktop com glibc 2.35 ou mais nova (Ubuntu 22.04+, Debian 12+, Fedora 36+, Arch atual…), em Wayland ou X11, e precisa da libxkbcommon e de drivers Vulkan ou OpenGL, que as distribuições desktop já trazem.

**Windows (x86_64)**

1. Baixe `pifbip-gui-vX.Y.Z-windows-x86_64.zip` na página da release.
2. Se quiser conferir, no PowerShell: `(Get-FileHash .\pifbip-gui-vX.Y.Z-windows-x86_64.zip).Hash` deve ser igual ao hash do arquivo `.sha256` (ignorando maiúsculas).
3. Extraia e execute `pifbip-gui.exe`. O SmartScreen pode avisar sobre um aplicativo sem assinatura: escolha **Mais informações → Executar assim mesmo**.

No Windows, pastas locais funcionam; locais SSH ainda não são suportados (o OpenSSH do Windows não tem multiplexação de conexões).

**Ferramentas opcionais** para prévias mais completas, procuradas no `PATH`:

- `ffmpeg`: prévia de vídeos.
- `pdftoppm` (poppler-utils): prévia de PDFs.

### Compilar a partir do código

Requer o toolchain do Rust (`mise install` configura a partir do `mise.toml`).

```bash
cargo build --release      # ou: mise run build
```

Isso gera os dois binários, `target/release/pifbip-gui` e `target/release/pifbip-cli`; copie qualquer um para o seu `PATH`. Para rodar a interface gráfica direto do repositório: `mise run gui`.

## Interface gráfica

```bash
pifbip-gui                                   # preencha a tela de configuração
pifbip-gui ~/Downloads ~/Organizados         # …ou já informe origem e destino
pifbip-gui ~/Downloads nas:/srv/fotos -d 1   # qualquer um dos lados pode ser remoto
```

0. **Idioma**: escolha **English** ou **Português (Brasil)** com ←/→ e Enter (ou clique numa bandeira). A tela aparece a cada início com a última escolha já selecionada; a bandeira no canto superior esquerdo da configuração a reabre.
1. **Configuração**: escolha origem e destino. Cada um tem a opção **LOCAL / SSH**, e digitar `host:/caminho` muda para SSH automaticamente. **TESTAR** conecta e conta arquivos e pastas; **PROCURAR** abre o seletor de pastas do sistema (só local). **Profundidade** define quantos níveis de subpastas da origem são lidos. Os últimos valores e o idioma ficam salvos em `~/.config/pifbip/recent.toml` (`%APPDATA%\pifbip\recent.toml` no Windows).
2. **Organização**: a lista de arquivos fica à esquerda (arquivos movidos e pulados esmaecidos, o atual marcado com ▶) e a prévia à direita. Digite no campo **MOVER PARA** para filtrar as pastas de destino; as usadas recentemente aparecem primeiro.
3. **Fim**: totais, com **VOLTAR** para rever o último arquivo, **NOVA SESSÃO** ou **SAIR**.

Na tela de organização tudo é feito pelo teclado:

| Tecla | Ação |
|---|---|
| **Enter** | Move para a pasta selecionada. A cada novo arquivo a pasta anterior já vem selecionada, então só Enter repete o último destino |
| **Ctrl+N** | Cria a pasta digitada e move para ela (recusado se o campo estiver vazio ou a pasta já existir) |
| **Tab** | Completa com a sugestão selecionada |
| **↑ / ↓** | Seleciona uma sugestão |
| **Espaço** ou **→** (campo vazio) | Pula o arquivo |
| **Ctrl+Z** ou **←** (campo vazio) | Volta um arquivo, desfazendo a movimentação (uma pasta criada por ela é removida quando fica vazia) |
| **Ctrl+R** | Renomeia a pasta de destino selecionada: abre uma janela com o nome pronto para editar (Enter salva, Esc cancela) |
| **Esc** | Volta à tela de configuração. O que já foi movido permanece; o histórico para desfazer é apagado |
| qualquer letra | Vai para o campo **MOVER PARA**, mesmo se ele perdeu o foco |

O **×** no canto superior direito de qualquer tela fecha o programa.

### Prévias

- **Imagens** (jpg, png, gif, webp, bmp…): resolução total, ajustada ao painel.
- **Vídeos**: tocados no painel na proporção original (requer `ffmpeg`).
- **PDFs**: a primeira página (requer `pdftoppm`).
- **Textos** (txt, md, csv, json, código-fonte…): o início do arquivo.
- **Outros**: nome, tamanho e tipo MIME.

### Locais SSH

Use o formato do scp, `host:/caminho` ou `usuario@host:/caminho`, ou qualquer apelido do `~/.ssh/config` (`nas:fotos` é relativo à pasta pessoal remota). O pifbip usa o `ssh` do sistema numa única conexão multiplexada, então apelidos, ssh-agent, `known_hosts` e ProxyJump funcionam como no seu terminal. Não há suporte a pedido de senha; use chaves ou um agente.

Movimentações dentro da mesma máquina são uma simples renomeação. Entre máquinas, o arquivo é copiado, o tamanho é conferido e só então o original é apagado, então uma transferência interrompida nunca perde um arquivo. As prévias remotas são baixadas em `~/.cache/pifbip/` (os três próximos arquivos são baixados antecipadamente) e removidas ao fim da sessão. O lado remoto precisa de um shell POSIX com `find`, `mv`, `mkdir`, `cat` e `wc`.

## CLI

![Demonstração do pifbip no terminal](https://raw.githubusercontent.com/vdufloth/pifbip/master/demo/demo.gif)

```bash
pifbip-cli <origem> <destino> [opções]
```

| Opção | Descrição |
|---|---|
| `-d`, `--depth N` | Quantos níveis de subpastas da origem procurar arquivos. `0` (padrão) = só arquivos do primeiro nível, `1` = inclui um nível de subpastas, etc. |
| `--image-mode MODO` | Modo de prévia de imagens: `auto` (padrão), `chafa` ou `viuer`. `auto` usa o chafa se estiver instalado, senão o viuer. Para prévias em resolução total use o `pifbip-gui`. |
| `-h`, `--help` | Mostra a ajuda e sai |

```bash
pifbip-cli ~/Downloads ~/Organizados         # organiza os arquivos do primeiro nível de Downloads
pifbip-cli ~/Downloads ~/Organizados -d 1    # inclui um nível de subpastas
```

Controles:

- Digite o nome de uma pasta e pressione **Enter** para mover o arquivo para ela (criada se não existir).
- **Tab** aceita a sugestão selecionada; **↑/↓** percorrem as sugestões, com as pastas usadas recentemente primeiro.
- **←** (campo vazio) volta ao arquivo anterior, desfazendo a movimentação.
- **→** ou **Enter** (campo vazio) pulam o arquivo.
- **Ctrl+R** renomeia a pasta selecionada.
- **Ctrl+C** ou **Esc** sai.

Prévias no terminal: imagens (gráficos do kitty, sixel ou meios-blocos Unicode; instalar o `chafa` deixa mais nítido), as 10 primeiras e 10 últimas linhas de textos, e nome, tamanho e tipo MIME para o resto.

## Desenvolvimento

As instruções de testes, arquivos de demonstração e releases estão na seção [Development](README.md#development) do README em inglês.

## Licença

[MIT](LICENSE)
