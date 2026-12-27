# The Linux smoke test of the P5 brief: Ubuntu, Rust, Mesa software rendering (lavapipe), Xvfb for
# X11, AT-SPI for accessibility, and fontconfig with DejaVu, the symbols a desktop has for what the
# bundled Inter lacks (`SYMBOL_FAMILIES`). It proves function, not performance: software rendering
# measures Mesa, not the toolkit.
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends \
        ca-certificates curl build-essential pkg-config git \
        libx11-dev libx11-xcb-dev libxcursor-dev libxrandr-dev libxi-dev \
        libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
        mesa-vulkan-drivers libvulkan1 libegl1 libgl1-mesa-dri \
        xvfb xdotool x11-utils \
        dbus dbus-x11 at-spi2-core python3 python3-pyatspi gir1.2-atspi-2.0 \
        fontconfig fonts-dejavu-core \
    && rm -rf /var/lib/apt/lists/*
# The toolchain the Mac uses.
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain 1.93.1
ENV PATH=/root/.cargo/bin:$PATH
