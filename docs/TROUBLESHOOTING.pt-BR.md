# Solução de problemas

[English (US)](TROUBLESHOOTING.md) | [Português (Brasil)](TROUBLESHOOTING.pt-BR.md)

Este guia parte do que o Compust escreve. Cada mensagem citada abaixo é o texto exato do código atual; o Compust escreve suas mensagens em inglês. Quando um problema não está aqui, [relate-o](BETA.pt-BR.md#relatar-um-problema) com o registro descrito abaixo.

## Primeiras verificações

Execute estes comandos na sessão X que o Compust deve compor:

```sh
compust --version
compust --diagnose
compust --check-config
```

`--diagnose` lista as extensões X que o Compust usa, se o XRender consegue desfocar e se o renderizador de GPU pode funcionar. Ele não assume a tela nem lê a configuração, então é seguro ao lado de outro compositor e com um arquivo de configuração quebrado. `--check-config` valida a configuração sem se conectar ao X11 e diz qual arquivo leu.

## Registros

O Compust escreve seu registro na saída de erro padrão. Iniciado de um terminal, o registro aparece ali. Iniciado por um gerenciador de janelas ou de login, ele vai para onde vai a saída de erro da sessão, muitas vezes `~/.xsession-errors`, ou `~/.local/share/sddm/xorg-session.log` com o SDDM, que reescreve esse arquivo a cada login. Para manter o registro num lugar conhecido, redirecione-o onde o Compust é iniciado:

```sh
compust 2>>"$HOME/.local/state/compust.log" &
```

`RUST_LOG` escolhe quanto é registrado. O padrão é `compust=info`, que registra o arquivo de configuração, o início, cada recurso alternativo e a parada. `RUST_LOG=compust=debug` registra mais e é o que um relato de problema precisa:

```sh
RUST_LOG=compust=debug compust 2>compust.log
```

Um início normal registra `configuration loaded` com o caminho do arquivo, ou `no configuration file found; using built-in defaults`, e depois `compositor started present=true windows=N`. `present=false` significa que os quadros são copiados com XRender sem esperar o monitor; veja [Present e vsync](#present-e-vsync).

## O Compust se recusa a iniciar

O Compust sai com status 1 e escreve `Error:` seguido do motivo.

| Mensagem | Causa | O que fazer |
| --- | --- | --- |
| `another compositor already owns this screen; stop it before starting Compust` | Outro compositor, ou outro Compust, está em execução nesta tela. | Pare-o, por exemplo com `pkill -x picom` ou `pkill -x compust`, e remova a linha que o inicia na configuração do gerenciador de janelas. Alguns gerenciadores, como o Xfwm4 e o KWin, têm compositor próprio, que deve ser desligado nas configurações deles. |
| `redirecting windows; another compositor may already be running` | Outro programa redirecionou as janelas sem reivindicar a seleção de compositor. | Encontre e pare esse programa. |
| `connecting to X11; check DISPLAY and Xauthority` | O Compust não alcançou o servidor X. A linha seguinte diz por quê, como `$DISPLAY variable not set`. | Inicie o Compust dentro da sessão X ou passe `--display :0`. Quando ele roda em outro contexto, como uma unidade do systemd ou o ssh, precisa do `DISPLAY` e do `XAUTHORITY` dessa sessão. |
| `server requires Composite 0.4 or newer`, ou o mesmo para DAMAGE, RENDER, XFIXES ou SHAPE | Falta ao servidor X uma extensão de que o Compust precisa. | `compust --diagnose` mostra quais estão `unavailable`. Xorg e XLibre oferecem todas por padrão; verifique se a configuração do servidor desativa alguma, como `Option "Composite" "Disable"`. |
| `loading <arquivo>` seguido de um motivo | O arquivo de configuração não pode ser lido ou é inválido. | `compust --check-config` mostra o mesmo motivo. Veja [Configuração](#a-configuração-não-é-aplicada). |

O Compust compõe sessões Xorg e XLibre. Numa sessão Wayland ele alcança apenas o Xwayland, que não é suportado.

## A tela está congelada ou preta

Mude para um console de texto com Ctrl+Alt+F3, entre e pare o Compust:

```sh
pkill -TERM -x compust
```

Depois volte à sessão, geralmente com Ctrl+Alt+F1 ou Ctrl+Alt+F2. Quando o Compust para, por sinal ou por falha, o servidor X devolve as janelas à tela e a área de trabalho volta a ser desenhada. Se o Compust não parar, `pkill -KILL -x compust` tem o mesmo efeito na tela.

## Present e vsync

Com `vsync = true`, o padrão, o Compust mostra seus quadros pela extensão Present, que espera a atualização do monitor. `vsync = false`, ou um servidor sem Present, copia os quadros com XRender assim que são desenhados, sem esperar; `compositor started` então informa `present=false`.

Dois recursos alternativos mantêm a tela viva quando o Present falha:

- `Present did not finish a submission; replacing its buffers`: um quadro não recebeu conclusão em um segundo. O Compust substitui seus buffers e desenha o quadro de novo. Uma única vez, após uma mudança de monitor, uma troca de console ou a volta da suspensão, é inofensivo. Se se repetir com a área de trabalho em uso, relate com o registro e o nome do driver.
- `Present rejected submission; continuing with XRender`: o servidor recusou um quadro. O Compust deixa de usar o Present pelo resto da sessão e copia os quadros com XRender, que pode ter tearing. Reiniciar o Compust tenta o Present de novo. Relate com o registro, pois isso significa que o driver e o Compust discordam sobre um buffer.

## Tearing

Uma linha horizontal que corta imagens em movimento vem tanto do driver quanto do Compust. O Present espera a atualização, mas o Compust copia um único buffer a cada quadro, e se essa cópia chega à tela entre duas atualizações depende do driver:

- O driver modesetting do XLibre ativa o TearFree por padrão.
- O driver modesetting do Xorg 21.1 não tem TearFree.
- Os drivers amdgpu e intel oferecem a opção `TearFree`; suas páginas de manual, amdgpu(4) e intel(4), a descrevem.
- O driver proprietário da NVIDIA não foi testado com o Compust.

Verifique primeiro se `compositor started` informa `present=true` e se o registro não tem recurso alternativo do Present. O registro do servidor X, geralmente `/var/log/Xorg.0.log` ou `~/.local/share/xorg/Xorg.0.log`, diz qual driver está em uso. Relatos de tearing com o Present ativo são úteis; inclua o servidor, o driver e os monitores.

## O renderizador de GPU volta ao XRender

`backend = "gl"` desenha com OpenGL ES na GPU do servidor X. Onde não consegue, o Compust registra um aviso e desenha com XRender, que produz os mesmos quadros:

| Mensagem | Causa |
| --- | --- |
| `the X server lacks DRI3 1.2; drawing with XRender` | O servidor não consegue compartilhar os buffers das janelas com a GPU. `compust --diagnose` mostra a versão do DRI3. |
| `the GPU renderer is unavailable; drawing with XRender: <motivo>` | O renderizador de GPU não conseguiu iniciar. O motivo nomeia a etapa, como `loading libEGL`, `opening an EGL display on the device` ou `creating an OpenGL ES context`. Verifique se o EGL do Mesa e o driver da GPU estão instalados. |
| `GPU rendering failed; continuing with XRender: <motivo>` | Um quadro falhou ao ser desenhado. O Compust usa XRender pelo resto da sessão, recargas incluídas, até reiniciar. |

Quando o renderizador de GPU inicia, o registro diz `drawing with the GPU` com o nome do dispositivo. Relatos de qualquer um desses recursos alternativos são úteis com essa linha, o motivo e a saída de `compust --diagnose`.

## A configuração não é aplicada

- `compust --check-config` nomeia o arquivo que o Compust lê. Sem `--config`, é `compust/compust.toml` em `$XDG_CONFIG_HOME`, por padrão `~/.config`, e depois em `$XDG_CONFIG_DIRS`, por padrão `/etc/xdg`.
- Um arquivo salvo com erro mantém as configurações em uso e registra `keeping the current configuration:` com o motivo, como um valor fora do intervalo ou uma configuração com nome errado. Configurações desconhecidas são erros, e a mensagem lista os nomes válidos.
- `saved configuration changes need SIGUSR1 to apply` significa que o Compust não consegue acompanhar o arquivo. Aplique as mudanças com `pkill -USR1 -x compust`. O mesmo sinal é necessário depois de criar o diretório de configuração com o Compust em execução.
- Regras comparam o texto exato: `xprop WM_CLASS _NET_WM_WINDOW_TYPE WM_NAME` mostra o que uma janela oferece, e `wm_class` compara a segunda string de `WM_CLASS`.
- Regras com `focused` precisam de um gerenciador de janelas que defina `_NET_ACTIVE_WINDOW`. O Xmonad a define só com `XMonad.Hooks.EwmhDesktops`; sem isso, toda janela conta como focada.
- `server lacks bilinear filtering; blur disabled` significa que o XRender não consegue desfocar neste servidor. O desfoque fica então desligado nos dois renderizadores.

## O Compust parou sozinho

- `Error: The X11 server closed the connection`: a sessão terminou ou o servidor X parou. Depois de sair da sessão, isso é esperado.
- O Compust para sem erro quando outro compositor assume a tela, como um iniciado com uma opção `--replace`.
- `Error: X11 request failed:` seguido de detalhes significa que o Compust recebeu um erro X que não espera. É um bug; relate-o com o registro de depuração.
