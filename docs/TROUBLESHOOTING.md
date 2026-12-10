# Troubleshooting

[English (US)](TROUBLESHOOTING.md) | [Português (Brasil)](TROUBLESHOOTING.pt-BR.md)

This guide starts from what Compust prints. Each message quoted below is the exact text of the current source. When a problem is not listed here, [report it](BETA.md#report-a-problem) with the log described below.

## First checks

Run these in the X session that Compust should compose:

```sh
compust --version
compust --diagnose
compust --check-config
```

`--diagnose` lists the X extensions Compust uses, whether XRender can blur, and whether the GPU renderer can run. It does not take over the screen or read the configuration, so it is safe beside another compositor and with a broken configuration file. `--check-config` validates the configuration without connecting to X11 and names the file it read.

## Logs

Compust writes its log to standard error. Started from a terminal, the log appears there. Started by a window manager or a display manager, it goes wherever the session's standard error goes, often `~/.xsession-errors`, or `~/.local/share/sddm/xorg-session.log` under SDDM, which SDDM rewrites at each login. To keep the log in a known place, redirect it where Compust is started:

```sh
compust 2>>"$HOME/.local/state/compust.log" &
```

`RUST_LOG` chooses how much is logged. The default is `compust=info`, which logs the configuration file, the start, every fallback, and the stop. `RUST_LOG=compust=debug` logs more and is what a bug report needs:

```sh
RUST_LOG=compust=debug compust 2>compust.log
```

A normal start logs `configuration loaded` with the file's path, or `no configuration file found; using built-in defaults`, then `compositor started present=true windows=N`. `present=false` means frames are copied with XRender without waiting for the monitor; see [Present and vsync](#present-and-vsync).

## Compust refuses to start

Compust exits with status 1 and prints `Error:` followed by the reason.

| Message | Cause | What to do |
| --- | --- | --- |
| `another compositor already owns this screen; stop it before starting Compust` | Another compositor, or another Compust, is running on this screen. | Stop it, for example with `pkill -x picom` or `pkill -x compust`, and remove its startup line from the window manager's configuration. Some window managers, such as Xfwm4 and KWin, have their own compositor, which must be turned off in their settings. |
| `redirecting windows; another compositor may already be running` | Another program redirected the windows without claiming the compositor selection. | Find and stop that program. |
| `connecting to X11; check DISPLAY and Xauthority` | Compust could not reach the X server. The next line says why, such as `$DISPLAY variable not set`. | Start Compust from inside the X session, or pass `--display :0`. When it runs from another context, such as a systemd unit or ssh, it needs that session's `DISPLAY` and `XAUTHORITY`. |
| `server requires Composite 0.4 or newer`, or the same for DAMAGE, RENDER, XFIXES, or SHAPE | The X server lacks an extension Compust needs. | `compust --diagnose` shows which ones are `unavailable`. Xorg and XLibre provide all of them by default; check whether the server's configuration disables one, such as `Option "Composite" "Disable"`. |
| `loading <file>` followed by a reason | The configuration file cannot be read or is invalid. | `compust --check-config` shows the same reason. See [Configuration](#the-configuration-is-not-applied). |

Compust composes Xorg and XLibre sessions. Under a Wayland session it reaches only Xwayland, which it does not support.

## The screen is frozen or black

Switch to a text console with Ctrl+Alt+F3, log in, and stop Compust:

```sh
pkill -TERM -x compust
```

Then return to the session, usually with Ctrl+Alt+F1 or Ctrl+Alt+F2. When Compust stops, by a signal or by a crash, the X server gives the windows back to the screen, so the desktop draws again. If Compust does not stop, `pkill -KILL -x compust` has the same effect on the screen.

## Present and vsync

With `vsync = true`, the default, Compust shows its frames through the Present extension, which waits for the monitor's refresh. `vsync = false`, or a server without Present, copies frames with XRender as soon as they are drawn, without waiting; `compositor started` then reports `present=false`.

Two fallbacks keep the screen alive when Present misbehaves:

- `Present did not finish a submission; replacing its buffers`: a frame received no completion within one second. Compust replaces its buffers and draws the frame again. If it happens once, after a monitor change, a console switch, or a resume from suspend, it is harmless. If it repeats while the desktop is in use, report it with the log and the driver's name.
- `Present rejected submission; continuing with XRender`: the server refused a frame. Compust stops using Present for the rest of the session and copies frames with XRender, which can tear. Restarting Compust tries Present again. Report it with the log, since it means the driver and Compust disagree about a buffer.

## Tearing

A horizontal line that cuts moving images comes from the driver as much as from Compust. Present waits for the refresh, but Compust copies one buffer each frame, and whether that copy reaches the screen between two refreshes depends on the driver:

- XLibre's modesetting driver enables TearFree by default.
- Xorg 21.1's modesetting driver has no TearFree.
- The amdgpu and intel drivers offer a `TearFree` option; their manual pages, amdgpu(4) and intel(4), describe it.
- NVIDIA's proprietary driver is untested with Compust.

Check first that `compositor started` reports `present=true` and that the log has no Present fallback. The X server's log, usually `/var/log/Xorg.0.log` or `~/.local/share/xorg/Xorg.0.log`, names the driver in use. Reports of tearing with Present enabled are useful; include the server, driver, and monitors.

## The GPU renderer falls back to XRender

`backend = "gl"` draws with OpenGL ES on the X server's GPU. Where it cannot, Compust logs a warning and draws with XRender, which produces the same frames:

| Message | Cause |
| --- | --- |
| `the X server lacks DRI3 1.2; drawing with XRender` | The server cannot share window buffers with the GPU. `compust --diagnose` shows the DRI3 version. |
| `the GPU renderer is unavailable; drawing with XRender: <reason>` | The GPU renderer could not start. The reason names the step, such as `loading libEGL`, `opening an EGL display on the device`, or `creating an OpenGL ES context`. Check that Mesa's EGL and the GPU's driver are installed. |
| `GPU rendering failed; continuing with XRender: <reason>` | A frame failed while drawing. Compust uses XRender for the rest of the session, reloads included, until it restarts. |

When the GPU renderer starts, the log says `drawing with the GPU` with the device's name. Reports of either fallback are useful with that line, the reason, and the output of `compust --diagnose`.

## The configuration is not applied

- `compust --check-config` names the file Compust reads. Without `--config`, it is `compust/compust.toml` under `$XDG_CONFIG_HOME`, by default `~/.config`, then under `$XDG_CONFIG_DIRS`, by default `/etc/xdg`.
- A file saved with an error leaves the running settings in place and logs `keeping the current configuration:` with the reason, such as a value out of range or a misspelled setting. Unknown settings are errors, and the message lists the valid names.
- `saved configuration changes need SIGUSR1 to apply` means Compust cannot watch the file. Apply changes with `pkill -USR1 -x compust`. The same signal is needed after creating the configuration directory while Compust runs.
- Rules match exact text: `xprop WM_CLASS _NET_WM_WINDOW_TYPE WM_NAME` shows what a window offers, and `wm_class` matches the second `WM_CLASS` string.
- Rules with `focused` need a window manager that sets `_NET_ACTIVE_WINDOW`. Xmonad sets it only with `XMonad.Hooks.EwmhDesktops`; without it, every window counts as focused.
- `server lacks bilinear filtering; blur disabled` means XRender cannot blur on this server. Blur then stays off in both renderers.

## Compust stopped on its own

- `Error: The X11 server closed the connection`: the session ended or the X server stopped. After a logout this is expected.
- Compust stops without an error when another compositor takes over the screen, such as one started with a `--replace` option.
- `Error: X11 request failed:` followed by details means Compust received an X error it does not expect. That is a bug; please report it with the debug log.
