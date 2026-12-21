# G1 compatibility matrix

The table below records the target system for the G1 platform feasibility spike. Handover §6.1 requires exact versions. Support is declared only for verified combinations.

- **Recorded:** 2026-12-20, from the running session on the target workstation.
- **Method:** read-only queries only. No package was installed, and no COSMIC process, setting or session file was changed. The commands appear in the last column. The boss read the root-only fields in session S1 on 2026-12-20 (`docs/g1/evidence/S1/`).
- **G1 status for this combination:** not verified. Phase 1, S1 and S2 ran on this version set (`docs/g1/phase1-report.md`, `docs/g1/s1-s2-report.md`). The ownership steps and the second-display steps have not run. This matrix records the target, not a supported combination.

## Version set under test

| Field | Value | Source command |
|---|---|---|
| Distribution | Fedora Linux 44 (COSMIC), `fedora-release-cosmic-44-19` | `cat /etc/os-release`, `rpm -qa` |
| COSMIC release | 1.12.0. All COSMIC packages are `1.12.0-2.fc44`. | `rpm -q` (see the next table) |
| cosmic-session | `cosmic-session-1.12.0-2.fc44.x86_64`. `cosmic-session --version` prints `cosmic-session 1.12.0`. | `rpm -q cosmic-session`, `cosmic-session --version` |
| cosmic-session upstream source | tag `epoch-1.12.0`, commit `3eaaa04844de1f5d8b1327471fd6fa8dd6cc3444` | `git ls-remote --tags`, Fedora dist-git `cosmic-session.spec` `%global commit` |
| cosmic-bg | `cosmic-bg-1.12.0-2.fc44.x86_64`, built 2026-11-26 | `rpm -q cosmic-bg` |
| cosmic-bg upstream source | tag `epoch-1.12.0`, commit `54c39c4f387b1bdc3aecd75071342026b7d8aef3` | `git ls-remote --tags`, Fedora dist-git `cosmic-bg.spec` `%global commit` |
| Fedora patches | None. Neither spec file at dist-git branch `f44` has a `Patch` line. The cosmic-bg spec only rewrites the default wallpaper path in `/usr/share/cosmic/com.system76.CosmicBackground/v1/all` and writes `same-on-all`. | dist-git `f44`: cosmic-bg `813aa8763c2c`, cosmic-session `642406cf99ec` |
| Compositor | `cosmic-comp-1.12.0-2.fc44.x86_64`, running as a child of `cosmic-session` | `rpm -q cosmic-comp`, `ps --forest` |
| Xwayland | `xorg-x11-server-Xwayland-24.1.15-1.fc44.x86_64`, rootless, started by cosmic-comp | `rpm -q`, `ps --forest` |
| Wayland library | `libwayland-client-1.26.0-1.fc44`, `libwayland-server-1.26.0-1.fc44` | `rpm -q` |
| Wayland protocols | See [Advertised Wayland globals](#advertised-wayland-globals). | registry probe |
| Session type | Wayland. logind session 10: `Type=wayland`, `Desktop=COSMIC`, `Service=cosmic-greeter`, `Seat=seat0`, `VTNr=1`. `XDG_CURRENT_DESKTOP=COSMIC`, `WAYLAND_DISPLAY=wayland-1`. | `loginctl show-session`, environment |
| Display manager | `greetd-0.10.3-6.fc44` with `cosmic-greeter-1.12.0-2.fc44`, session entry `/usr/share/wayland-sessions/cosmic.desktop` (`Exec=/usr/bin/start-cosmic`) | `rpm -q`, `/etc/greetd/cosmic-greeter.toml` |
| systemd | `systemd-259.10-1.fc44`. `cosmic-session` places each component in a transient user scope, for example `app.slice/cosmic-bg.scope`. | `rpm -q`, `/proc/<pid>/cgroup` |
| Kernel (running) | `7.3.8-200.fc44.x86_64`, `#1 SMP PREEMPT_DYNAMIC Sun Dec 6 18:00:04 UTC 2026`. Phase 1, S1 and S2 ran on this kernel. | `uname -r`, `uname -v` |
| Kernel (default boot) | `7.3.9-200.fc44.x86_64` (`/boot/vmlinuz-7.3.9-200.fc44.x86_64`). The next reboot starts 7.3.9, not the running 7.3.8. That changes the version set: test plan R8 then requires a new matrix column and a rerun of the completed steps. No G1 step has run on 7.3.9. | `sudo grubby --default-kernel` (S1) |
| Kernel (installed, not running) | `7.3.7-200.fc44`, `7.3.9-200.fc44` | `rpm -q kernel-core` |
| GPU | Intel Arc Pro B50, Battlemage G21, PCI `03:00.0`, ID `8086:e212`, subsystem `8086:1114`, one tile (`tile0`), 16303 MB video memory | `lspci -nnk`, `/sys/class/drm/card0/device/*`, `glxinfo -B` |
| GPU kernel driver | `xe`, in-tree module of kernel 7.3.8-200.fc44 (`/lib/modules/7.3.8-200.fc44.x86_64/kernel/drivers/gpu/drm/xe/xe.ko.xz`). The module has no separate version string. | `lspci -k`, `modinfo xe` |
| GPU firmware package | `intel-gpu-firmware-20261124-1.fc44`, `linux-firmware-20261124-1.fc44`. Files requested by `xe` for Battlemage: `xe/bmg_guc_70.bin`, `xe/bmg_huc.bin`, `i915/bmg_dmc.bin`. All three are present. | `rpm -q`, `modinfo xe`, `ls /usr/lib/firmware` |
| GPU firmware (loaded versions) | Under kernel 7.3.8-200.fc44: DMC v2.6 (`i915/bmg_dmc.bin`). GuC 70.83.0 on GT0 and on GT1 (`xe/bmg_guc_70.bin`). HuC 8.2.10 on GT1 (`xe/bmg_huc.bin`). Not read under 7.3.9. | `sudo dmesg` (S1, test plan step A.2) |
| Mesa | `26.3.2-3.fc44` (`mesa-vulkan-drivers`, `mesa-dri-drivers`, `mesa-libEGL`, `mesa-libgbm`) | `rpm -q` |
| Vulkan | Loader `vulkan-loader-1.4.341.0-1.fc44`. GPU0: Intel ANV (`DRIVER_ID_INTEL_OPEN_SOURCE_MESA`), API 1.4.363, driver 26.3.2, conformance 1.4.0.0, discrete GPU. GPU1: llvmpipe (LLVM 22.1.8), CPU type. | `vulkaninfo --summary` |
| OpenGL | 4.6 Core Profile, Mesa 26.3.2, renderer `Mesa Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` | `glxinfo -B` |
| libdrm | `libdrm-2.4.134-1.fc44` | `rpm -q` |
| Video acceleration | `intel-media-driver-26.1.5-1.fc44` (relevant to the G6 video baseline only) | `rpm -q` |
| Display 1 | DP-1, Dell S3422DWG, 800 × 330 mm, 3440 × 1440 at 59.973 Hz (current and preferred mode, modes up to 143.975 Hz), scale 100 %, transform normal, adaptive sync not supported, position 0,0 | `cosmic-randr list` |
| Display 2 | None. Connectors DP-2 to DP-4 and HDMI-A-1 to HDMI-A-4 on card0 are disconnected. The boss must source a second display with a scale and refresh rate different from DP-1. | `/sys/class/drm/card0-*/status` |
| Other adapters | None in hardware. Only `card0` and `renderD128` exist. The CPU (AMD Ryzen 7 7800X3D) has an integrated GPU, but the kernel does not expose it. Multi-adapter behaviour can only be observed against llvmpipe. | `ls /sys/class/drm`, `lspci` |
| Memory | 62 GiB | `free -g` |

## COSMIC packages

All COSMIC packages installed on the target have version `1.12.0-2.fc44`:

- Session and shell: `cosmic-session`, `cosmic-comp`, `cosmic-bg`, `cosmic-panel`, `cosmic-applets`, `cosmic-greeter`, `cosmic-idle`, `cosmic-osd`, `cosmic-notifications`.
- Settings: `cosmic-settings`, `cosmic-settings-daemon`, `cosmic-randr`, `xdg-desktop-portal-cosmic`.
- Applications: `cosmic-app-library`, `cosmic-launcher`, `cosmic-workspaces`, `cosmic-files`, `cosmic-edit`, `cosmic-term`, `cosmic-player`, `cosmic-screenshot`, `cosmic-store`, `cosmic-osk`, `cosmic-initial-setup`.
- Data: `cosmic-icon-theme`, `cosmic-wallpapers`.

Other COSMIC-related packages: `cosmic-config-fedora-0~git.20241103.1.d35e087-5.fc44`, `cutecosmic-qt6-0.1^git20260121.8e58441-3.fc44`. There is no `libcosmic` package. libcosmic is vendored into each binary.

cosmic-bg 1.12.0 builds against `smithay-client-toolkit` 0.20.0, `cosmic-protocols` commit `815b2c5df84a4a82eb8fb505343f8ebde6aefc38` and `cosmic-config` from libcosmic commit `be7937d5c2495d002311709d0e68c3f8f845265a` (cosmic-bg `Cargo.lock` at the tag).

## Advertised Wayland globals

cosmic-comp advertises these globals to an ordinary, unsandboxed client in the user's session. The list can differ for sandboxed clients, and for clients that the compositor treats as privileged.

| Global | Version | Relevance to G1 |
|---|---|---|
| `zwlr_layer_shell_v1` | 5 | Layer surfaces (`Layer::Background`) |
| `wp_fractional_scale_manager_v1` | 1 | Fractional scaling |
| `wp_viewporter` | 1 | Viewport scaling |
| `wl_compositor` | 5 | Surfaces. Version 5 is below 6, so `wl_surface.preferred_buffer_scale` is not available. |
| `wl_subcompositor` | 1 | Subsurfaces (cosmic-bg fade) |
| `wp_alpha_modifier_v1` | 1 | cosmic-bg fade |
| `wl_output` | 4 | Outputs |
| `zxdg_output_manager_v1` | 3 | Output names and logical geometry |
| `zwp_linux_dmabuf_v1` | 6 | GPU buffer sharing (wgpu Vulkan WSI) |
| `wp_linux_drm_syncobj_manager_v1` | 1 | Explicit synchronisation |
| `wl_drm` | 2 | Legacy Mesa buffer path |
| `wp_presentation` | 2 | Presentation timing (G6 frame pacing) |
| `ext_session_lock_manager_v1` | 1 | Session lock |
| `cosmic_session_lock_layer_manager_v1` | 1 | Shows a layer surface while the session is locked. cosmic-bg uses it. See the ownership candidates. |
| `ext_idle_notifier_v1` | 2 | Idle state |
| `zwlr_output_manager_v1` | 4 | Output configuration (`cosmic-randr`) |
| `zcosmic_output_manager_v1` | 3 | COSMIC output extensions |
| `zwlr_output_power_manager_v1` | 1 | Output power (DPMS) |
| `wl_shm` | 2 | Shared-memory buffers (cosmic-bg draws with it) |
| `wl_seat` | 9 | Input |

Other globals advertised: `cosmic_a11y_manager_v1` 2, `cosmic_corner_radius_manager_v1` 2, `ext_background_effect_manager_v1` 1, `ext_data_control_manager_v1` 1, `ext_foreign_toplevel_image_capture_source_manager_v1` 1, `ext_foreign_toplevel_list_v1` 1, `ext_image_copy_capture_manager_v1` 1, `ext_output_image_capture_source_manager_v1` 1, `ext_workspace_manager_v1` 1, `org_kde_kwin_server_decoration_manager` 1, `wl_data_device_manager` 3, `wl_fixes` 1, `wp_cursor_shape_manager_v1` 2, `wp_drm_lease_device_v1` 1, `wp_pointer_warp_v1` 1, `wp_security_context_manager_v1` 1, `wp_single_pixel_buffer_manager_v1` 1, `xdg_activation_v1` 1, `xdg_wm_base` 7, `xdg_wm_dialog_v1` 1, `zcosmic_keyboard_layout_manager_v1` 1, `zcosmic_overlap_notify_v1` 1, `zcosmic_toplevel_info_v1` 3, `zcosmic_toplevel_manager_v1` 4, `zcosmic_workspace_image_capture_source_manager_v1` 1, `zcosmic_workspace_manager_v2` 2, `zwlr_data_control_manager_v1` 2, `zwp_idle_inhibit_manager_v1` 1, `zwp_input_method_manager_v2` 1, `zwp_keyboard_shortcuts_inhibit_manager_v1` 1, `zwp_pointer_constraints_v1` 1, `zwp_pointer_gestures_v1` 3, `zwp_primary_selection_device_manager_v1` 1, `zwp_relative_pointer_manager_v1` 1, `zwp_tablet_manager_v2` 1, `zwp_text_input_manager_v3` 1, `zwp_virtual_keyboard_manager_v1` 1, `zxdg_decoration_manager_v1` 1, `zxdg_exporter_v2` 1, `zxdg_importer_v2` 1.

### How the globals were read

`wayland-info` is not installed (Fedora package `wayland-utils`). It was not installed, because installation needs permission. The list above comes from a short C client that only binds `wl_registry`, prints each global and disconnects. The client was compiled against the installed `wayland-devel-1.26.0` in a temporary directory outside the repository and then deleted:

```c
#include <stdio.h>
#include <wayland-client.h>
static void g(void*d,struct wl_registry*r,uint32_t n,const char*i,uint32_t v){printf("%s %u\n",i,v);}
static void gr(void*d,struct wl_registry*r,uint32_t n){}
static const struct wl_registry_listener l={g,gr};
int main(){struct wl_display*d=wl_display_connect(NULL);if(!d)return 1;
struct wl_registry*r=wl_display_get_registry(d);wl_registry_add_listener(r,&l,NULL);
wl_display_roundtrip(d);wl_display_disconnect(d);return 0;}
```

Build and run: `gcc -o reg reg.c $(pkg-config --cflags --libs wayland-client) && ./reg | sort`.

## Tools

| Tool | Status |
|---|---|
| `wayland-info` | Missing (package `wayland-utils`). Replaced by the registry probe above. |
| `eglinfo` | Missing (package `egl-utils`). Not needed: `glxinfo` and `vulkaninfo` cover the driver versions. |
| `drm_info` | Missing. Not needed for the fields above. |
| `wlr-randr` | Missing. `cosmic-randr` covers the outputs. |
| `vulkaninfo`, `glxinfo`, `clinfo`, `cosmic-randr`, `lspci` | Present |
| `cosmic-comp --version` | Not run. The source was not checked for a `--version` path, and starting a second compositor instance is not acceptable. The version comes from RPM. |
| `cosmic-bg --version` | Not run. cosmic-bg 1.12.0 has no `--version` handling (`src/main.rs:137-294`), so the command would start a second cosmic-bg on the live session. |

## Open fields

| Field | Why it is open | How it is closed |
|---|---|---|
| Version set under kernel 7.3.9-200.fc44 | The default boot kernel differs from the running one. The partial S3 run (2026-12-21) ran on 7.3.9. The firmware versions under 7.3.9 are not yet read. | After the next reboot, record `uname -r` and the firmware versions again (S1 steps 2 and 3), and add a column for the new set (test plan R8) |
| Second display model, mode, scale and refresh | No second display yet | Test plan section D [deferred: second display] |
