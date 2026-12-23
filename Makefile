# XENUS - Solo Coding Desktop Environment
#
#   make              build xenus + XENUS BIOS + the X test helpers + plugins
#   make debug        build xenus-debug (-O0 -g) in build-debug/
#   make test         HAL tests, App API tests, BIOS tests, Xvfb suites
#   make run          run xenus (needs a running X server / $DISPLAY)
#   make bios         build only xenus-bios and the xfirm launcher
#   make test-bios    run the BIOS engine unit test
#   make test-bios-gui run the Xvfb BIOS end-to-end smoke test
#   make hal          build only the HAL static library
#   make plugins      build only the example/test plugin shared objects
#   make install      install into $(PREFIX), DESTDIR is honoured
#   make uninstall    remove files recorded by the native installer manifest
#   make test-install test staged install, reinstall and safe uninstall
#   make clean        remove build artifacts (never sources or docs)
#
# No architecture specific flags (-march/-mcpu/...) are used: the project is
# compiled natively for the target (ARM64, x86_64, ...) with the system
# compiler.

CC        = gcc
AR       ?= ar

# always-on: language level + portability warnings
STD       := -std=c11 -D_POSIX_C_SOURCE=200809L
WARN      := -Wall -Wextra -Wpedantic
# optimisation; override with   make OPT=-O0   or just use  make debug
OPT       ?= -O2

CFLAGS    = $(STD) $(WARN) $(OPT) $(EXTRA_CFLAGS)
# public App API headers live in include/, the API itself in src/api + src/plugin
CPPFLAGS += -Iinclude
LDFLAGS   ?= $(EXTRA_LDFLAGS)
LDLIBS    ?= -lX11 -ldl -lcrypt

# Optional D-Bus notification service.  When pkg-config cannot provide
# libdbus the same API builds as a capability-reporting stub.
DBUS_CFLAGS := $(shell pkg-config --cflags dbus-1 2>/dev/null)
DBUS_LIBS   := $(shell pkg-config --libs dbus-1 2>/dev/null)
DBUS_LIBDIR := $(shell pkg-config --variable=libdir dbus-1 2>/dev/null)
DBUS_SYS_SO := $(firstword $(wildcard /usr/lib/$(shell $(CC) -dumpmachine)/libdbus-1.so.3) \
                          $(wildcard /usr/lib/$(shell $(CC) -dumpmachine)/libdbus-1.so))
ifneq ($(findstring termux,$(DBUS_LIBDIR)),)
# Termux pkg-config points at Android/bionic libraries; use the host soname.
DBUS_LIBS := $(DBUS_SYS_SO)
endif
ifneq ($(strip $(DBUS_LIBS)),)
CPPFLAGS  += $(DBUS_CFLAGS) -DXENUS_HAVE_DBUS
endif

PREFIX    ?= /usr
BINDIR    ?= $(PREFIX)/bin
LIBDIR    ?= $(PREFIX)/lib
INCDIR    ?= $(PREFIX)/include
SHAREDIR  ?= $(PREFIX)/share/xenus
DESTDIR   ?=
INSTALL_DEV ?= 1
UNINSTALL_FORCE ?= 0

BIN       = xenus
DEBUGBIN  = xenus-debug
BIOSBIN   = xenus-bios
XFIRMBIN  = xfirm
XRECOVERYBIN = xrecovery
OBJDIR    = build
DEBUGDIR  = build-debug

# UCore is implemented in Rust and exported as a staticlib over the C ABI.
CARGO       ?= cargo
UCORE_RS_DIR = rust/ucore
UCORE_PROFILE ?= release
ifeq ($(UCORE_PROFILE),debug)
UCORE_RS_FLAGS =
UCORE_RLIB = $(UCORE_RS_DIR)/target/debug/libxenus_ucore.a
else
UCORE_RS_FLAGS = --release
UCORE_RLIB = $(UCORE_RS_DIR)/target/release/libxenus_ucore.a
endif
UCORE_RS_SRC = $(wildcard $(UCORE_RS_DIR)/src/*.rs) $(UCORE_RS_DIR)/Cargo.toml \
               $(UCORE_RS_DIR)/Cargo.lock
# native artifacts required by Rust's static libstd (glibc targets)
RUST_LIBS = -lpthread -lm -lrt -lutil

# Native multimedia engine (Rust, zero external crates): Image Viewer,
# Video Player and Music Player drive the installed FFmpeg CLI directly.
MEDIA_RS_DIR = rust/media
MEDIA_RLIB   = $(MEDIA_RS_DIR)/target/release/libxenus_media.a
MEDIA_RS_SRC = $(wildcard $(MEDIA_RS_DIR)/src/*.rs) \
               $(MEDIA_RS_DIR)/Cargo.toml $(MEDIA_RS_DIR)/Cargo.lock

# Native Installation Manager (Rust, no external crates).
INSTALLER_RS_DIR = rust/installer
INSTALLER_BIN    = $(INSTALLER_RS_DIR)/target/release/xenus-installer
INSTALLER_RS_SRC = $(wildcard $(INSTALLER_RS_DIR)/src/*.rs) \
                   $(INSTALLER_RS_DIR)/Cargo.toml $(INSTALLER_RS_DIR)/Cargo.lock

HALDIR    = hal
# hard limit for the Xvfb suite so `make test` can never hang
TEST_TIMEOUT ?= 300

SRC = src/main.c src/util.c src/ui.c src/config.c src/wm.c src/input.c \
      src/panel.c src/dock.c src/launcher.c src/apps.c src/msgbox.c src/fm.c \
      src/desktop.c src/security_gui.c src/text_editor.c src/taskbar.c src/system_center.c \
      src/settings.c src/settings_prefs.c src/control_center.c src/notification_center.c src/auth_screen.c \
      src/motion.c src/overview.c src/winfx.c src/session.c src/tray.c src/panel_modules.c \
      src/notification_service.c src/wallpaper.c src/fm_ops.c src/clipboard.c src/status.c \
      src/audio_bridge.c src/media_viewer.c src/graphics/graphics_engine.c
OBJ = $(patsubst %.c,$(OBJDIR)/%.o,$(SRC))

# the App API + plugin system: a static library shared by xenus and the tests
APISRC = src/api/common.c src/api/config.c \
         src/api/notification.c src/api/window.c src/api/app.c src/api/net.c \
         src/config_channels.c src/android_api.c \
         src/core/ucore_log.c src/core/auth.c \
         src/bios/bios_config.c \
         src/security/core.c src/security/store.c \
         src/security/audit.c src/security/capability.c \
         src/security/sandbox.c src/security/resource.c
APIOBJ = $(patsubst %.c,$(OBJDIR)/%.o,$(APISRC))
APILIB = $(OBJDIR)/libxenusapp.a

# XENUS BIOS (X-FIRM): standalone GUI + engine and the xfirm opener.
BIOSSRC = src/bios/bios_config.c src/bios/bios_backend.c
BIOSOBJ = $(patsubst %.c,$(OBJDIR)/%.o,$(BIOSSRC))
BIOSLIB = $(OBJDIR)/bios/libxenusbios.a
BIOSUIOBJ = $(OBJDIR)/src/bios/bios_ui.o
XFIRMOBJ = $(OBJDIR)/src/bios/xfirm.o
BIOSDEPS = include/xenus/bios.h src/bios/bios_backend.h

DEP = $(OBJ:.o=.d) $(APIOBJ:.o=.d) $(BIOSOBJ:.o=.d) $(BIOSUIOBJ:.o=.d) \
      $(XFIRMOBJ:.o=.d)

TESTBIN = tests/testclient tests/rootpixel tests/screenshot tests/api_test \
          tests/security_test tests/cache_test tests/cache_equiv_test \
          tests/ucore_test tests/bios_test \
          tests/config_manager_test tests/auth_test tests/memory_safety_test \
          tests/runner_test tests/config_channels_test \
          tests/notification_service_test tests/wallpaper_test tests/fm_ops_test \
          tests/clipboard_test tests/status_test tests/net_dns_test \
          tests/apps_registry_test tests/spawn_argv_test \
          tests/graphics_engine_test tests/graphics_prefs_test \
          tests/android_api_test tests/audio_bridge_test tests/media_api_test

# The cache engine now lives in Rust (rust/ucore/src/cache.rs).  The C module
# is kept unmodified as the equivalence/benchmark reference, with renamed
# symbols so both implementations can be linked into one test binary.
CACHE_REF_OBJ = $(OBJDIR)/cache_ref.o
CACHE_REF_RENAMES = -Dxenus_cache_register=xenus_cache_ref_register \
                    -Dxenus_cache_set=xenus_cache_ref_set \
                    -Dxenus_cache_unregister=xenus_cache_ref_unregister \
                    -Dxenus_cache_tick=xenus_cache_ref_tick \
                    -Dxenus_cache_enforce=xenus_cache_ref_enforce \
                    -Dxenus_cache_trim=xenus_cache_ref_trim \
                    -Dxenus_cache_bytes=xenus_cache_ref_bytes
NETTEST  = tests/net_test

# plugin shared objects (needed by the API tests)
PLUGIN_DIR = $(OBJDIR)/plugins
EXAMPLE_SO  = $(PLUGIN_DIR)/libxenus-example.so
BADVER_SO   = $(PLUGIN_DIR)/test-badver.so
FAILINIT_SO = $(PLUGIN_DIR)/test-failinit.so
PLUGINS     = $(EXAMPLE_SO) $(BADVER_SO) $(FAILINIT_SO)

all: $(BIN) $(TESTBIN) $(BIOSBIN) $(XFIRMBIN) $(XRECOVERYBIN) $(INSTALLER_BIN)

# Both Rust staticlibs embed the same rustc runtime; the only strong duplicate
# definitions are rust_eh_personality (unused, panic=abort) and std's
# ARGV_INIT_ARRAY (a constructor pointer). Allow the linker to coalesce them
# so the multimedia engine stays an independent staticlib for other apps.
$(BIN): $(OBJ) $(APILIB) $(UCORE_RLIB) $(MEDIA_RLIB)
	$(CC) $(CFLAGS) $(LDFLAGS) -Wl,--allow-multiple-definition -o $@ $(OBJ) \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) $(MEDIA_RLIB) \
		-Wl,--end-group \
		$(LDLIBS) $(DBUS_LIBS) $(RUST_LIBS)

$(UCORE_RLIB): $(UCORE_RS_SRC)
	@mkdir -p $(dir $@)
	$(CARGO) build --manifest-path $(UCORE_RS_DIR)/Cargo.toml \
		$(UCORE_RS_FLAGS) --offline --locked

$(MEDIA_RLIB): $(MEDIA_RS_SRC)
	@mkdir -p $(dir $@)
	$(CARGO) build --manifest-path $(MEDIA_RS_DIR)/Cargo.toml \
		--release --offline --locked

$(INSTALLER_BIN): $(INSTALLER_RS_SRC)
	@mkdir -p $(dir $@)
	$(CARGO) build --manifest-path $(INSTALLER_RS_DIR)/Cargo.toml \
		--release --offline --locked

$(APILIB): $(APIOBJ)
	@mkdir -p $(dir $@)
	rm -f $@
	$(AR) rcs $@ $(APIOBJ)

$(BIOSLIB): $(BIOSOBJ)
	@mkdir -p $(dir $@)
	$(AR) rcs $@ $(BIOSOBJ)

$(BIOSBIN): $(BIOSUIOBJ) $(BIOSLIB) $(BIOSDEPS)
	$(CC) $(CFLAGS) $(LDFLAGS) -o $@ $(BIOSUIOBJ) $(BIOSLIB) -lX11

$(XRECOVERYBIN): src/recovery/xrecovery.c src/core/auth.c \
                 src/bios/bios_config.c $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -s -o $@ \
		src/recovery/xrecovery.c src/core/auth.c src/bios/bios_config.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

$(XFIRMBIN): $(XFIRMOBJ) $(OBJDIR)/src/bios/bios_config.o $(BIOSDEPS)
	$(CC) $(CFLAGS) $(LDFLAGS) -o $@ $(XFIRMOBJ) \
		$(OBJDIR)/src/bios/bios_config.o -lX11

bios: $(BIOSBIN) $(XFIRMBIN)

$(OBJDIR)/%.o: %.c
	@mkdir -p $(dir $@)
	$(CC) $(CPPFLAGS) $(CFLAGS) -MMD -MP -c -o $@ $<

tests/%: tests/%.c
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ $< $(LDLIBS)

tests/cache_test: tests/cache_test.c src/cache.h $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/cache_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

# Direct-exec vs shell decision for spawn(): '#' must stay literal argv.
tests/spawn_argv_test: tests/spawn_argv_test.c src/util.c src/util_internal.h \
                       $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/spawn_argv_test.c src/util.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

$(CACHE_REF_OBJ): src/cache.c src/cache.h
	@mkdir -p $(dir $@)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(CACHE_REF_RENAMES) -c -o $@ src/cache.c

# Rust engine vs C reference: same call sequences, identical observable state.
tests/cache_equiv_test: tests/cache_equiv_test.c src/cache.h \
                        $(CACHE_REF_OBJ) $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/cache_equiv_test.c \
		$(CACHE_REF_OBJ) -Wl,--start-group $(APILIB) $(UCORE_RLIB) \
		-Wl,--end-group $(LDLIBS) $(RUST_LIBS)

# A/B benchmark of both implementations inside one process (not part of `all`).
tests/cache_bench: tests/cache_bench.c src/cache.h $(CACHE_REF_OBJ) \
                   $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/cache_bench.c \
		$(CACHE_REF_OBJ) -Wl,--start-group $(APILIB) $(UCORE_RLIB) \
		-Wl,--end-group $(LDLIBS) $(RUST_LIBS)

bench-cache: tests/cache_bench
	./tests/cache_bench

tests/android_api_test: tests/android_api_test.c $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/android_api_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

tests/audio_bridge_test: tests/audio_bridge_test.c src/audio_bridge.c \
                         include/xenus/audio_bridge.h
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ \
		tests/audio_bridge_test.c src/audio_bridge.c $(LDLIBS)

tests/media_api_test: tests/media_api_test.c include/xenus/media.h $(MEDIA_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/media_api_test.c \
		$(MEDIA_RLIB) $(LDLIBS) $(RUST_LIBS)

tests/security_test: tests/security_test.c src/util.c $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/security_test.c \
		src/util.c -Wl,--start-group $(APILIB) $(UCORE_RLIB) \
		-Wl,--end-group $(LDLIBS) $(RUST_LIBS)

tests/ucore_test: tests/ucore_test.c $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/ucore_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

tests/runner_test: tests/runner_test.c include/xenus/runner.h $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/runner_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

tests/bios_test: tests/bios_test.c src/bios/bios_config.c $(BIOSDEPS)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/bios_test.c \
		src/bios/bios_config.c $(LDLIBS)

tests/config_manager_test: tests/config_manager_test.c $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/config_manager_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

tests/config_channels_test: tests/config_channels_test.c $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/config_channels_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

tests/notification_service_test: tests/notification_service_test.c \
                                 src/notification_service.c $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ \
		tests/notification_service_test.c src/notification_service.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(DBUS_LIBS) $(RUST_LIBS)

tests/wallpaper_test: tests/wallpaper_test.c src/wallpaper.c \
                      $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ \
		tests/wallpaper_test.c src/wallpaper.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

tests/fm_ops_test: tests/fm_ops_test.c src/fm_ops.c
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ \
		tests/fm_ops_test.c src/fm_ops.c $(LDLIBS)

tests/clipboard_test: tests/clipboard_test.c src/clipboard.c
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ \
		tests/clipboard_test.c src/clipboard.c $(LDLIBS)

tests/status_test: tests/status_test.c src/status.c $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ \
		tests/status_test.c src/status.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

tests/graphics_engine_test: tests/graphics_engine_test.c \
                            src/graphics/graphics_engine.c \
                            src/graphics/graphics_engine.h $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ \
		tests/graphics_engine_test.c src/graphics/graphics_engine.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(DBUS_LIBS) $(RUST_LIBS)

tests/graphics_prefs_test: tests/graphics_prefs_test.c \
                           $(OBJDIR)/src/settings_prefs.o $(OBJDIR)/src/config.o \
                           $(OBJDIR)/src/util.o $(APILIB) $(UCORE_RLIB)
	$(CC) -Isrc $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ \
		tests/graphics_prefs_test.c $(OBJDIR)/src/settings_prefs.o \
		$(OBJDIR)/src/config.o $(OBJDIR)/src/util.o \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(DBUS_LIBS) $(RUST_LIBS)

tests/auth_test: tests/auth_test.c src/core/auth.c include/xenus/ucore.h \
                 src/bios/bios_config.c $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -s -o $@ tests/auth_test.c \
		src/core/auth.c src/bios/bios_config.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

tests/memory_safety_test: tests/memory_safety_test.c $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/memory_safety_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

tests/api_test: tests/api_test.c $(APILIB) $(UCORE_RLIB) $(PLUGINS)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/api_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

$(EXAMPLE_SO): plugins/example/example.c $(wildcard include/xenus/*.h)
	@mkdir -p $(dir $@)
	$(CC) $(CPPFLAGS) $(CFLAGS) -fPIC -shared -o $@ $<

$(BADVER_SO): tests/plugins/badver.c $(wildcard include/xenus/*.h)
	@mkdir -p $(dir $@)
	$(CC) $(CPPFLAGS) $(CFLAGS) -fPIC -shared -o $@ $<

$(FAILINIT_SO): tests/plugins/failinit.c $(wildcard include/xenus/*.h)
	@mkdir -p $(dir $@)
	$(CC) $(CPPFLAGS) $(CFLAGS) -fPIC -shared -o $@ $<

plugins: $(PLUGINS)

$(NETTEST): tests/net_test.c $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/net_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

test-net: $(NETTEST)
	./$(NETTEST)

# Rust DNS codec (rust/ucore/src/dns.rs) equivalence + hostile input test.
tests/net_dns_test: tests/net_dns_test.c src/api/net_dns.h $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) -Isrc $(CFLAGS) $(LDFLAGS) -o $@ tests/net_dns_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

# Rust app registry (rust/ucore/src/apps.rs) equivalence test: menu assembly,
# Terminal=true composition, file kinds and PATH lookup against the old C code.
tests/apps_registry_test: tests/apps_registry_test.c src/apps_rust.h \
                          $(APILIB) $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) -Isrc $(CFLAGS) $(LDFLAGS) -o $@ tests/apps_registry_test.c \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

# a separate object directory keeps the release build intact
debug:
	@$(MAKE) BIN=$(DEBUGBIN) OBJDIR=$(DEBUGDIR) OPT="-O0 -g" \
		UCORE_PROFILE=debug $(DEBUGBIN)

run: $(BIN)
	./$(BIN) $(ARGS)

hal:
	$(MAKE) -C $(HALDIR) all

test: $(BIN) $(TESTBIN) hal $(INSTALLER_BIN)
	@echo "== HAL tests =="
	$(MAKE) -C $(HALDIR) test
	@echo "== XENUS installation tests =="
	bash tests/install_test.sh $(INSTALLER_BIN)
	@echo "== XENUS cache tests =="
	./tests/cache_test
	@echo "== XENUS cache engine equivalence (C reference vs Rust) =="
	./tests/cache_equiv_test
	@echo "== XENUS UCore tests =="
	./tests/ucore_test
	@echo "== XENUS DNS codec tests =="
	./tests/net_dns_test
	@echo "== XENUS app registry tests =="
	./tests/apps_registry_test
	@echo "== XENUS spawn argv tests =="
	./tests/spawn_argv_test
	@echo "== XENUS runner tests =="
	./tests/runner_test
	@echo "== XENUS BIOS engine tests =="
	./tests/bios_test
	@echo "== XENUS Config Manager tests =="
	./tests/config_manager_test
	@echo "== XENUS Config Channels tests =="
	./tests/config_channels_test
	@echo "== XENUS notification service tests =="
	@if command -v dbus-run-session >/dev/null 2>&1; then \
		dbus-run-session -- ./tests/notification_service_test; \
	else \
		./tests/notification_service_test; \
	fi
	@echo "== XENUS wallpaper manager tests =="
	./tests/wallpaper_test
	@echo "== XENUS file operation tests =="
	./tests/fm_ops_test
	@echo "== XENUS clipboard tests =="
	./tests/clipboard_test
	@echo "== XENUS live status tests =="
	./tests/status_test
	@echo "== XENUS authentication tests =="
	./tests/auth_test
	@echo "== XENUS memory safety tests =="
	./tests/memory_safety_test
	@echo "== XENUS Graphics Engine tests =="
	./tests/graphics_engine_test
	./tests/graphics_prefs_test
	@echo "== XENUS native media tests =="
	./tests/media_api_test
	@echo "== XENUS App API tests =="
	./tests/api_test $(EXAMPLE_SO) $(BADVER_SO) $(FAILINIT_SO)
	@echo "== XENUS security boundary tests =="
	./tests/security_test $(EXAMPLE_SO)
	@echo "== XENUS test suite (limit $(TEST_TIMEOUT)s) =="
	timeout -k 10 $(TEST_TIMEOUT) bash tests/run_tests.sh

test-bios: $(BIOSBIN) $(XFIRMBIN) tests/bios_test
	./tests/bios_test

test-bios-gui: $(BIOSBIN) $(XFIRMBIN)
	bash tests/bios_ui_test.sh

test-install: $(BIN) $(BIOSBIN) $(XFIRMBIN) $(XRECOVERYBIN) $(INSTALLER_BIN)
	bash tests/install_test.sh $(INSTALLER_BIN)

INSTALL_ARGS = --source "$(CURDIR)" --prefix "$(PREFIX)" \
               --bindir "$(BINDIR)" --libdir "$(LIBDIR)" \
               --includedir "$(INCDIR)" --sharedir "$(SHAREDIR)" \
               --app-lib "$(APILIB)" --ucore-lib "$(UCORE_RLIB)"
ifneq ($(strip $(DESTDIR)),)
INSTALL_ARGS += --destdir "$(DESTDIR)"
endif
ifeq ($(INSTALL_DEV),0)
INSTALL_ARGS += --no-dev
endif
ifeq ($(UNINSTALL_FORCE),1)
UNINSTALL_ARGS = --force
endif

install: $(BIN) $(APILIB) $(UCORE_RLIB) $(BIOSBIN) $(XFIRMBIN) $(XRECOVERYBIN) $(INSTALLER_BIN)
	$(INSTALLER_BIN) install $(INSTALL_ARGS)

uninstall: $(INSTALLER_BIN)
	$(INSTALLER_BIN) uninstall $(INSTALL_ARGS) $(UNINSTALL_ARGS)

clean:
	rm -f tests/cache_equiv_test tests/cache_bench
	rm -rf $(OBJDIR) $(DEBUGDIR) $(UCORE_RS_DIR)/target $(INSTALLER_RS_DIR)/target \
		$(MEDIA_RS_DIR)/target
	rm -f src/*.o $(BIN) $(DEBUGBIN) $(BIOSBIN) $(XFIRMBIN) $(XRECOVERYBIN) $(TESTBIN)
	$(MAKE) -C $(HALDIR) clean

-include $(DEP)

.PHONY: all debug run hal plugins test test-install test-net test-bios test-bios-gui \
        bench-cache bios install uninstall clean
