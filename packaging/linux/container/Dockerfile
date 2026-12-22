FROM almalinux:9@sha256:02df05719ef287ebd0df0a1eedb9172a00bd70703aed7b25660e426b8e0d6047
RUN dnf --assumeyes --setopt=install_weak_deps=False --enablerepo=crb install \
        gcc gcc-c++ pkgconf-pkg-config rpm-build fontconfig-devel wayland-devel \
        libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel \
    && dnf clean all
