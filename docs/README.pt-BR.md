<p align="center">
  <img src="../assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

[English](README.en.md) · [简体中文](../README.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · **Português (Brasil)** · [Русский](README.ru.md)

O RBay é uma ferramenta de monitoramento e gerenciamento de NAS escrita em Rust. O cliente nativo para macOS usa GPUI para mostrar em tempo real o uso de CPU e memória, a atividade dos discos, o tráfego de rede e o estado dos contêineres Docker. O agente funciona no Linux e no macOS e, por padrão, é somente leitura. Você pode testar a demonstração offline sem conta na nuvem e sem instalar o agente.

## Três formas de começar

### 1. Ver apenas a interface (demo offline)

Se você já tem o pacote do aplicativo, dê um clique duplo em **RBay.app**. Para compilar a partir do código-fonte em um Mac com Xcode e Rust stable:

```sh
./scripts/build.sh
open dist/RBay.app
```

Por padrão é exibido o host virtual **Atlas**. As métricas são geradas localmente: a demo não consulta hosts remotos nem monta compartilhamentos, e ao reabrir o app ela volta ao modo demo. A compilação usa a arquitetura local com assinatura ad hoc e não passa por notarização da Apple.

### 2. Ver dados reais no seu Mac

Na raiz do código-fonte, execute:

```sh
./scripts/try-local.sh
```

O script compila o cliente e o agente se faltarem binários, gera um token de uso único, inicia o agente local e conecta o aplicativo. Ao fechar a janela, o agente temporário é encerrado e nenhum serviço de sistema é instalado. Em caso de conflito de porta, use `RBAY_PORT=18791 ./scripts/try-local.sh`.

### 3. Conectar seu próprio NAS (Linux)

1. Confirme que o host consegue executar binários Linux independentes e possui acesso SSH. Um endereço SMB comum ou o painel web do fabricante não fornece métricas diretamente. Use o binário `rbay-agent` da sua arquitetura ou compile a partir da raiz do repositório:
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. Gere um token aleatório (por exemplo, 48 caracteres alfanuméricos em um gerenciador de senhas), informe-o no Bash sem exibir na tela e inicie o agente:
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   Com um pacote Linux pré-compilado, entre na pasta extraída e troque a última linha por `./rbay-agent`. Por padrão, o agente escuta apenas em `127.0.0.1:8791`.
3. Em um novo terminal no Mac, abra um encaminhamento local de porta via SSH (substituindo usuário e endereço) e mantenha a sessão aberta:
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. Abra o RBay, clique em **Conectar dispositivo → Adicionar dispositivo**, mantenha o modo `RBay Agent` e o endereço `http://127.0.0.1:8791`, cole o token e clique em **Verificar e conectar**. Para um segundo host, escolha outra porta local. Também é possível usar o endereço HTTPS do seu próprio proxy reverso.

## Idioma da interface

Você pode trocar o idioma a qualquer momento em **Idioma** na barra lateral ou pelo menu **Language**. O RBay oferece **Seguir o sistema** mais 13 opções regionais; a escolha vale imediatamente e fica salva neste Mac. Para definir o idioma em uma única execução, use `--lang`, por exemplo:

```sh
dist/RBay.app/Contents/MacOS/RBay --lang pt-BR
```

## Telas e atalhos de teclado

| Atalho | Tela | O que mostra |
| --- | --- | --- |
| ⌘1 | Visão geral | CPU, memória, temperatura e E/S de disco. Clique em um cartão para ver carga por núcleo e histórico de 5 min, 15 min e 1 h |
| ⌘2 | Armazenamento | Espaço usado no volume do sistema e volumes montados; o modo Portal compatível também pode retornar pools e datasets |
| ⌘3 | Rede | Velocidade em tempo real e totais por hora, dia e mês. O agente contabiliza em UTC sem separar tráfego interno e externo |
| ⌘4 | Contêineres Docker | Filtro por estado e visualização da imagem ao expandir. Exige `RBAY_DOCKER=1` explícito no host; não eleva privilégios |
| ⌘5 | Compartilhamentos | Abre os caminhos SMB configurados diretamente no Finder, sem assumir credenciais nem operações de arquivo |
| ⌘6 | Serviços | Abre no navegador seus links HTTPS personalizados e os do diretório HTTPS de mesma origem |
| ⌘7 | Dispositivos e conexão | Adicionar, trocar, editar, remover ou reconectar hosts, ou voltar à demo a qualquer momento |

Atalhos extras: **⌘R** atualiza manualmente, **⇧⌘P** pausa ou retoma a atualização automática e **⌘W** encerra o app. Sensores ausentes exibem `—`. Histórico e tráfego ficam na memória do agente e recomeçam após reiniciar. Taxas ao vivo atualizam a cada ~2 s e a capacidade pode ter atraso de até um minuto. Volumes diferentes podem compartilhar o mesmo disco; não some seus valores diretamente.

**Console web, arquivos e armazenamento:** Inicie o agente com `RBAY_WEB=1`, abra `http://127.0.0.1:8791/console/` localmente ou pelo túnel SSH e informe o mesmo token. O acesso aos arquivos vem desativado. Defina `RBAY_FILES_ROOT` como o caminho absoluto de uma pasta dedicada já existente para navegar e baixar arquivos em modo somente leitura. Com `RBAY_FILES_WRITE=1`, qualquer pessoa com o token de administrador também pode enviar arquivos, criar pastas, renomear itens, movê-los para a lixeira, restaurá-los e ajustar o limite de alerta e a reserva de espaço livre. As permissões do Docker são independentes.

**Gerenciamento opcional de contêineres:** Confira o contexto do Docker e `DOCKER_HOST`. Inicie o agente com `RBAY_DOCKER=1` e `RBAY_MANAGE=containers`. Qualquer pessoa com o token de administrador poderá iniciar, parar e reiniciar todos os contêineres gerenciáveis da lista. Expanda uma linha para ver as ações. O cliente solicita confirmação antes de parar ou reiniciar. O agente impede a parada ou reinicialização de contêineres com `--rm` porque o Docker os removeria. Remova `RBAY_MANAGE` e reinicie o agente para voltar ao modo somente leitura. A demonstração e o portal continuam no modo somente leitura.

## Vários pools e RBay OS

Com `RBAY_WEB=1`, use `RBAY_SITE` em vez de `RBAY_FILES_ROOT` para indicar a pasta privada que contém `pools.json`. Cada pool usa uma pasta existente ou um ponto de montagem. No Mac, abra **Membros** ou **Compartilhamentos de rede** pela tela de arquivos compartilhados. Os membros entram no console web com tokens individuais e só têm as permissões de arquivo concedidas em cada pool. As regras SMB/NFS geram rascunhos de configuração para você revisar e aplicar manualmente no servidor.

No Mac, execute `RBay Console.command` para testar `Team` (leitura e gravação) e `Archive` (somente leitura). Consulte `os/IMAGE.md` para criar imagens de disco virtual inicializáveis baseadas no Debian 13 para ARM64 e amd64. O arquivo `os/INSTALL.md` descreve a instalação, a atualização, a reversão e a recuperação.

Para instalar em uma máquina física, use a ISO AMD64 (BIOS/UEFI) ou ARM64 (UEFI). Faça backup dos dados e confirme manualmente o disco de destino. [ISO · 简体中文](../os/iso/README.md)

## Privacidade, dados e segurança

- O Mac grava apenas nome do dispositivo, endereço, modo de conexão, caminhos SMB e links de serviços em `~/Library/Application Support/RBay/servers.json`. Não coloque segredos nesses campos. O token de acesso fica apenas na memória do processo durante a sessão e precisa ser informado novamente ao reiniciar. Remover um dispositivo altera apenas a configuração local do Mac.
- Fora de endereços de loopback locais, apenas HTTPS é aceito e o cliente não segue redirecionamentos. Exemplos: `smb://nas.local/Shared` e `https://photos.example.org` (vários itens separados por vírgula, sem usuário, senha, parâmetros de consulta ou fragmentos).
- O modo **Portal compatível** destina-se apenas a serviços HTTPS que implementam o mesmo protocolo JSON com controle de acesso por rede ou proxy reverso; não envia token, separa tráfego de Internet e LAN e usa os rótulos de horário do portal. Veja a [documentação do agente](../agent/README.md) e o [modelo de dados](../src/model.rs).
- Em caso de tempo limite esgotado, verifique o túnel SSH ou a rede. Se aparecer aviso de amostra expirada, confira o agente e os relógios de sistema das duas máquinas. No modo demo, adicione ou selecione um dispositivo real antes de diagnosticar um servidor.

## Desenvolvimento, verificação e empacotamento local

O cliente Mac e o agente bloqueiam dependências separadamente. No Linux, basta compilar e testar dentro de `agent/`, sem bibliotecas gráficas. No Mac, a partir da raiz do repositório:

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

O primeiro `--probe` testa a demo offline; o segundo sobe um agente local real. Para testar um agente já em execução, defina `RBAY_TOKEN` no ambiente e passe `--probe --url http://127.0.0.1:8791`. O código de saída é `1` em falha de verificação e `2` em erro de argumento.

Para empacotar localmente a partir de um checkout Git limpo com Python 3.11+, execute `python3 scripts/package.py`: exporta um pacote de código-fonte sem histórico Git, inclui o pacote Mac se os binários estiverem compilados e empacota também versões Linux se houver builds cruzados em `dist/rbay-agent-linux-{x86_64,aarch64}`. Recompile todos os binários a partir do mesmo commit antes de empacotar; o script não envia nada para a rede.

O código do projeto usa a [licença MIT](../LICENSE); dependências de terceiros mantêm suas próprias licenças.
