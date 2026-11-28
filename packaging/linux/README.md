# Linux Packaging & Runtime Guide (Arch Linux + GNOME Wayland/X11)

## 1. System Dependencies (Arch Linux)
```bash
sudo pacman -S --needed \
  webkit2gtk-4.1 gtk3 libsoup3 base-devel curl wget file openssl \
  appmenu-gtk-module libappindicator-gtk3 librsvg \
  clang llvm cmake pkgconf pipewire pipewire-pulse wireplumber alsa-lib dbus \
  wayland mesa libdrm libxcb \
  xdg-desktop-portal xdg-desktop-portal-gnome gnome-keyring
```

Ensure PipeWire user services are active:
```bash
systemctl --user --now enable pipewire pipewire-pulse wireplumber
```

## 2. Building Arch Package (`makepkg`)
```bash
# Place source tarball or build locally from repo root
NO_STRIP=true makepkg -si
```

## 3. Building AppImage
Build release AppImages on an Ubuntu 24.04 (`glibc 2.39+`, PipeWire `>= 1.0`) baseline rather than rolling Arch Linux so the AppImage targets a consistent distribution baseline:
```bash
NO_STRIP=true npx tauri build --bundles appimage
```

## 4. GNOME Wayland Troubleshooting
- **Global shortcuts:** Wayland requires `org.freedesktop.portal.GlobalShortcuts` (GNOME 48+). On older GNOME versions, bind a custom shortcut in **GNOME Settings → Keyboard → View and Customize Shortcuts** running `echo-ai --toggle`.
- **Always on Top / Overlay Positioning:** Wayland (`xdg-shell`) prevents client windows from setting global screen coordinates or forcing `alwaysOnTop` on Mutter. Right-click the overlay window title/edge and pick **Always on Top**, or run via XWayland (`GDK_BACKEND=x11 echo-ai`).
- **Transparent Window Rendering Glitches (NVIDIA / Mesa):** Launch with `WEBKIT_DISABLE_DMABUF_RENDERER=1 echo-ai`.
