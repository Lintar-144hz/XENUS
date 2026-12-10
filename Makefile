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
      src/motion.c src/overview.c src/winfx.c
OBJ = $(patsubst %.c,$(OBJDIR)/%.o,$(SRC))

# the App API + plugin system: a static library shared by xenus and the tests
APISRC = src/cache.c src/api/common.c src/api/config.c \
         src/api/notification.c src/api/window.c src/api/app.c src/api/net.c \
         src/config_manager.c \
         src/core/ucore_log.c src/core/auth.c \
         src/bios/bios_config.c \
         src/plugin/loader.c src/plugin/manager.c \
         src/security/core.c src/security/scanner.c src/security/policy.c \
         src/security/audit.c src/security/capability.c \
         src/security/sandbox.c src/security/bait.c \
         src/security/mirage.c src/security/resource.c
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
          tests/security_test tests/cache_test tests/ucore_test tests/bios_test \
          tests/config_manager_test tests/auth_test tests/memory_safety_test \
          tests/runner_test
NETTEST  = tests/net_test

# plugin shared objects (needed by the API tests)
PLUGIN_DIR = $(OBJDIR)/plugins
EXAMPLE_SO  = $(PLUGIN_DIR)/libxenus-example.so
BADVER_SO   = $(PLUGIN_DIR)/test-badver.so
FAILINIT_SO = $(PLUGIN_DIR)/test-failinit.so
PLUGINS     = $(EXAMPLE_SO) $(BADVER_SO) $(FAILINIT_SO)

all: $(BIN) $(TESTBIN) $(BIOSBIN) $(XFIRMBIN) $(XRECOVERYBIN) $(INSTALLER_BIN)

$(BIN): $(OBJ) $(APILIB) $(UCORE_RLIB)
	$(CC) $(CFLAGS) $(LDFLAGS) -o $@ $(OBJ) \
		-Wl,--start-group $(APILIB) $(UCORE_RLIB) -Wl,--end-group \
		$(LDLIBS) $(RUST_LIBS)

$(UCORE_RLIB): $(UCORE_RS_SRC)
	@mkdir -p $(dir $@)
	$(CARGO) build --manifest-path $(UCORE_RS_DIR)/Cargo.toml \
		$(UCORE_RS_FLAGS) --offline --locked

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
		-Wl,--start-group $(UCORE_RLIB) -Wl,--end-group \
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

tests/cache_test: tests/cache_test.c src/cache.c src/cache.h
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ tests/cache_test.c \
		src/cache.c $(LDLIBS)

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

tests/auth_test: tests/auth_test.c src/core/auth.c include/xenus/ucore.h \
                 src/bios/bios_config.c $(UCORE_RLIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -s -o $@ tests/auth_test.c \
		src/core/auth.c src/bios/bios_config.c \
		-Wl,--start-group $(UCORE_RLIB) -Wl,--end-group \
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
	@echo "== XENUS UCore tests =="
	./tests/ucore_test
	@echo "== XENUS runner tests =="
	./tests/runner_test
	@echo "== XENUS BIOS engine tests =="
	./tests/bios_test
	@echo "== XENUS Config Manager tests =="
	./tests/config_manager_test
	@echo "== XENUS authentication tests =="
	./tests/auth_test
	@echo "== XENUS memory safety tests =="
	./tests/memory_safety_test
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
	rm -rf $(OBJDIR) $(DEBUGDIR) $(UCORE_RS_DIR)/target $(INSTALLER_RS_DIR)/target
	rm -f src/*.o $(BIN) $(DEBUGBIN) $(BIOSBIN) $(XFIRMBIN) $(XRECOVERYBIN) $(TESTBIN)
	$(MAKE) -C $(HALDIR) clean

-include $(DEP)

.PHONY: all debug run hal plugins test test-install test-net test-bios test-bios-gui \
        bios install uninstall clean
