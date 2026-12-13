# wake-pc 2.0.0

[Русский](README.md)

Turn on a computer by voice with Wake-on-LAN (WoL) for YaJarvis.

## Why use it

From the couch, say “Джарвис, включи компьютер” (“Jarvis, turn on the computer”). The speaker sends a command over your home network and the PC starts. You can leave your phone on the desk and skip the walk to the power button.

## Requirements

**Speaker.** You need YaJarvis **0.10.39** or later and the build for your speaker’s architecture. The release includes ARM64 and ARMv7 archives. Sending WoL requires no extra plugins or system changes.

**Computer and network.** The network adapter and motherboard must support WoL from the power state you plan to use. For wake after a full shutdown, check for S5 support. Connect the PC by Ethernet. The speaker can use Wi-Fi if both devices share a Layer 2 broadcast domain and can reach each other. Guest networks or client isolation can block the packets.

**BIOS/UEFI.** Disable ErP/EuP. Enable Wake on LAN or Power On By PCI-E. The names vary by motherboard.

**Windows.** Disable Fast Startup. In the Ethernet adapter properties, enable Wake on Magic Packet, disable Wake on Pattern Match, and allow the adapter to wake the computer. Enable Shutdown Wake-On-Lan if available.

## Installation

1. In the YaJarvis panel, open **Подключения → Плагины → Плагин из файла** (Connections → Plugins → Install from file).
2. Select the ZIP for your speaker. Leave the archive compressed.

   | Speaker architecture | Archive |
   |---|---|
   | ARM64 (`aarch64`) | `jarvis-plugin-arm64.zip` |
   | ARMv7 (`armv7l`) | `jarvis-plugin-armv7.zip` |

3. Check that **wake-pc 2.0.0** appears in the list and is enabled. Installing it over the Lua version with the same ID replaces that version.

If `wake-pc` becomes available in the YaJarvis catalog, you can also install it from its catalog entry.

## Configuration

Open **Включить компьютер · WoL** (Turn on computer · WoL). Enter the computer list first, save it, and check the settings. Then allow wake requests and save again.

| Field in the panel | What to enter |
|---|---|
| **Разрешить включение** (Allow wake requests) | Off by default to prevent accidental wake-ups before you verify the list. Turn it on to send packets. |
| **Компьютеры** (Computers) | One `name = MAC` entry per line. Use the wired adapter’s address. The limits are 32 computers, 48 characters per name, and 8192 bytes for the entire list. |
| **Компьютер по умолчанию** (Default computer) | The name to use when a command omits the target. Leave it blank for a single PC. For multiple PCs, specify a name from the list. |
| **Количество пакетов** (Packet count) | From 1 to 6 packets per command. Default is 4. |
| **Интервал, с** (Interval in seconds) | An integer from 1 to 10. Default is 2. The interval applies between packets. The first packet goes out as soon as the plugin handles the command. |

The following addresses are fictional. Replace them with your computers’ MAC addresses.

```text
рабочий = 02:00:00:00:00:01
домашний = 02:00:00:00:00:02
```

With `рабочий` as the default, “Включи ПК” targets that computer. In Windows, run `ipconfig /all` and find the physical address of the Ethernet adapter in use. Replace the hyphens with colons.

**Проверить настройки** (Check settings) validates the list, default name, packet count, and interval. It reports empty lists, duplicate names, formatting errors, and values outside the allowed ranges. Each MAC must be a unicast address consisting of six hexadecimal pairs separated by colons. The result indicates whether sending is enabled and whether the plugin detected the subnet. The check sends no packets and does not check the PC’s power state.

## Voice commands

The built-in command examples are in Russian. After “Джарвис”, say “включи” (turn on) or “запусти” (start) followed by “компьютер”, “ПК”, “комп”, “системник”, “десктоп”, “машина” (“машину”), or “ноут”.

- “Джарвис, включи компьютер” or “Джарвис, запусти ПК” targets the default computer.
- “Джарвис, включи компьютер рабочий” uses the form `включи компьютер <name>`.
- “Джарвис, включи домашний” uses the short form `включи <name>`.

Use a name from the list. If the profile supports tool calls, the model may handle less familiar wording through the plugin’s tool.

## How to test

1. Shut down the PC fully. Leave power and Ethernet connected.
2. Check the link light on the router port connected to the PC. It should usually stay on or blink.
3. Wait 20 seconds.
4. Say “Джарвис, включи компьютер”. Wait for the reply before addressing Alice.
5. If the PC stays off, see [Troubleshooting](#troubleshooting).

## How it works

The plugin builds a magic packet containing the selected PC’s MAC address and sends it to UDP port 9. Successive packets alternate between the subnet broadcast address and `255.255.255.255`. If subnet detection fails, only the latter address is available.

The plugin sends WoL traffic only on the local network. It listens on no ports and accepts no incoming connections. “Включаю компьютер” (“Turning on the computer”) acknowledges the send request. The plugin does not verify that the PC boots.

## Important details

### Power after shutdown

**Disable Windows Fast Startup.** Check this early if the PC wakes from sleep but stays off after shutdown. Fast Startup uses hybrid shutdown, which can leave the adapter disarmed. In Control Panel, open **Power Options → Choose what the power buttons do → Change settings that are currently unavailable**, clear **Turn on fast startup**, and save. Wake from S5 depends on the motherboard, firmware, and network adapter. [Windows power states and WoL](https://learn.microsoft.com/en-us/windows/win32/power/system-power-states)

**Disable ErP/EuP in BIOS/UEFI.** This energy-saving mode can cut standby power to the network adapter. Also check Wake on LAN or Power On By PCI-E. [Example BIOS and Windows settings](https://www.asus.com/global/support/faq/1045950/)

**Check the router port.** If the link light goes out when you shut down the PC, check the port status in the router panel. Some routers let you disable the LEDs while the link stays up. If the wired link is down, the adapter cannot receive the packet. Check standby power, the cable, and ErP.

### Network adapter and Windows driver

Open **Device Manager → Network adapters → Ethernet adapter properties → Power Management**. On some Realtek drivers, the first checkbox, **Allow the computer to turn off this device to save power**, controls the next two. If they are greyed out, select the first checkbox, allow the device to wake the computer, and restrict wake-ups to magic packets.

If the wake options are missing, install the manufacturer’s driver and check the adapter specifications. Some adapters support wake only from sleep. Others lack WoL support entirely.

In a Windows terminal, list the devices armed for wake. Look for your Ethernet adapter.

```powershell
powercfg -devicequery wake_armed
```

After a wake-up, check the source.

```powershell
powercfg /lastwake
```

Windows may identify the network adapter after sleep. After a boot from S5, the history can be empty even when WoL worked. A listing in `wake_armed` alone does not guarantee wake from S5. [Powercfg reference](https://learn.microsoft.com/en-us/windows-hardware/design/device-experiences/powercfg-command-line-options)

### Packet bursts and network boundaries

Immediately after shutdown, the adapter may need time to enter standby. With the defaults, packets go out at approximately 0, 2, 4, and 6 seconds after the plugin handles the command. If the first packet arrives too early, a later packet can still wake the PC. A PC that is already on continues running normally.

This setup requires the speaker and PC to share a broadcast domain. A typical router does not forward local broadcasts across subnets or over the internet. Check that Wi-Fi and Ethernet are bridged and that client isolation is off.

### Repeated speech in Live mode

You may hear “Включа… включаю компьютер”. The cloud model can start speaking before the local matcher recognizes the command in the Live transcript. YaJarvis then reads the plugin’s reply. The observed cases each produced one WoL burst. The plugin sends the first packet as soon as the command matches, without waiting for speech to finish. Recognition time before the match depends on the profile.

In classic (pipeline) mode, YaJarvis obtains the transcript, handles the command, and then speaks the result. This avoids competition with a streaming Live reply. [Live handling](https://github.com/newfpv/YaJarvis/blob/v0.10.39/jarvis/core/src/engine.rs#L3623-L3706) · [Classic mode](https://github.com/newfpv/YaJarvis/blob/v0.10.39/jarvis/core/src/classic_voice.rs#L151-L154)

## Troubleshooting

| Symptom | Possible cause | What to do |
|---|---|---|
| PC never starts | Sending is disabled, the MAC is wrong, the link is down, or S5 wake is unsupported | Check the plugin settings, Ethernet MAC, router port, Fast Startup, ErP, and Wake on LAN. |
| PC starts intermittently | Adapter is still entering standby or broadcasts are getting lost | Wait 20 seconds after shutdown. Start with 4 packets spaced 2 seconds apart. Check Wi-Fi isolation. |
| Command is not recognized | Microphone is inactive, the name differs from the list, or Alice interrupted the conversation | Check the microphone, set a default PC, and say “Джарвис, включи ПК” on its own. |
| Plugin is missing from the panel | Wrong architecture or an older core | Check the speaker architecture and YaJarvis version, then select the matching ZIP. |
| WoL stopped working after reinstalling Windows | The driver changed or power settings were reset | Install the manufacturer’s driver. Recheck Fast Startup, Wake on Magic Packet, Wake on Pattern Match, and `wake_armed`. |

## Security

The Rust plugin inherits the privileges of `jarvisd`, including root when the core runs as root. Install the archive from a trusted source.

The plugin’s only network action is sending a magic packet on the LAN. It listens on no ports, accepts no inbound connections, and sends no data to the internet. A YaJarvis cloud profile may contact its speech service. WoL requires no port forwarding. Do not forward ports for this plugin.

## Compatibility

Tested on **Yandex Station Lite 2** (`plum`, ARM64), firmware `0.378.1.19.4915900967.20261204.142`, with YaJarvis `0.10.39`. Tests covered the Russian command “Джарвис, включи ПК” in Live mode, four outgoing UDP packets, and automatic plugin startup after rebooting the speaker.

On 13 December 2026, S5 wake was verified with **wake-pc 2.0.0** on a **Yandex Station Lite 2** (`plum`, ARM64) running firmware `0.378.1.19.4915900967.20261204.142`, Linux kernel `4.9.113`, and YaJarvis `0.10.39`. The fully shut down PC powered on after the command “Джарвис, включи ПК” (“Jarvis, turn on the PC”).

Testing of the main 2.0.0 package did not cover ARMv7, other speakers or firmware versions, pipeline mode, or the full set of commands with multiple PCs.

## Removal

Open **Подключения → Плагины → wake-pc → Удалить** (Connections → Plugins → wake-pc → Remove). In YaJarvis 0.10.39, removing a plugin installed from a ZIP deletes its directory, data, and settings entry. To keep the computer list and settings, disable the plugin in its panel instead. [Disable and uninstall code](https://github.com/newfpv/YaJarvis/blob/v0.10.39/jarvis/core/src/plugins/mod.rs#L1127-L1218)

## License

[MIT](LICENSE).
