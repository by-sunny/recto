%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
%global _binary_payload w19.zstdio

Name: recto
Version: %{recto_version}
Release: 1
Summary: Viewer for PDF documents with annotations and forms
License: MIT OR Apache-2.0
BuildArch: x86_64

Recommends: vulkan-loader
Recommends: mesa-vulkan-drivers
Recommends: libwayland-client
Recommends: xdg-desktop-portal
Recommends: xdg-utils
Requires: hicolor-icon-theme
Requires: (vulkan-loader or libglvnd-egl)

%description
Recto opens PDF documents in tabs. It searches, highlights, draws, adds notes,
text and pictures, fills in forms and saves the result in the file.

Printed and handwritten text in scanned pages is recognized on the computer
itself. Signatures are added as pictures, digital signatures are not supported.

%install
mkdir -p %{buildroot}
cp -a %{recto_files}/. %{buildroot}/

%files
%defattr(-,root,root,-)
%license /usr/share/licenses/recto
/usr/bin/recto
/usr/share/applications/io.github.by_sunny.recto.desktop
/usr/share/metainfo/io.github.by_sunny.recto.metainfo.xml
/usr/share/icons/hicolor/*/apps/io.github.by_sunny.recto*
/usr/share/icons/hicolor/*/mimetypes/application-pdf.*
