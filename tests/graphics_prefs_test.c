#include "xenus.h"
#include "settings_prefs.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

Config cfg;
Xenus sc;

static int failures;

#define CHECK(cond, msg) do { \
    if (!(cond)) { \
        fprintf(stderr, "FAIL: %s\n", msg); \
        failures++; \
    } \
} while (0)

int main(void)
{
    char home[] = "/tmp/xenus-gfxprefs-XXXXXX";
    char dir[512], path[128];

    if (!mkdtemp(home)) {
        perror("mkdtemp");
        return 2;
    }
    snprintf(dir, sizeof(dir), "%s/.config", home);
    mkdir(dir, 0700);
    snprintf(dir, sizeof(dir), "%s/.config/xenus", home);
    mkdir(dir, 0700);
    snprintf(path, sizeof(path), "%s/.config/xenus/config", home);
    setenv("HOME", home, 1);

    config_defaults(&cfg);
    snprintf(cfg.config_path, sizeof(cfg.config_path), "%s", path);
    CHECK(settings_prefs_init() == 0, "settings prefs initialise");
    CHECK(settings_prefs_set_graphics(1, 1, 1, 0, 1, 1) == 0,
          "graphics settings save");

    config_defaults(&cfg);
    snprintf(cfg.config_path, sizeof(cfg.config_path), "%s", path);
    CHECK(config_load(&cfg, path) == 0, "config reload");
    CHECK(cfg.graphics_engine == 1, "master persisted");
    CHECK(cfg.graphics_adaptive == 1, "adaptive persisted");
    CHECK(cfg.graphics_spatial == 1, "spatial persisted");
    CHECK(cfg.graphics_temporal == 0, "temporal stays off");
    CHECK(cfg.graphics_interpolation == 1, "interpolation persisted");
    CHECK(cfg.graphics_pacing == 1, "pacing persisted");

    settings_prefs_shutdown();
    config_defaults(&cfg);
    snprintf(cfg.config_path, sizeof(cfg.config_path), "%s", path);
    CHECK(settings_prefs_init() == 0, "settings prefs reload init");
    CHECK(cfg.graphics_engine == 1 && cfg.graphics_adaptive == 1 &&
          cfg.graphics_spatial == 1 && cfg.graphics_interpolation == 1 &&
          cfg.graphics_pacing == 1,
          "Config Manager applies persisted graphics keys");
    CHECK(settings_prefs_set_graphics(1, 1, 0, 0, 1, 1) == 0,
          "half wallpaper pair normalises on save");
    config_defaults(&cfg);
    snprintf(cfg.config_path, sizeof(cfg.config_path), "%s", path);
    CHECK(config_load(&cfg, path) == 0, "config reload after half pair");
    CHECK(cfg.graphics_adaptive == 0 && cfg.graphics_spatial == 0 &&
          cfg.graphics_engine == 1,
          "half wallpaper pair persisted off together");
    settings_prefs_shutdown();

    unlink(path);
    snprintf(dir, sizeof(dir), "%s/.config/xenus", home);
    rmdir(dir);
    snprintf(dir, sizeof(dir), "%s/.config", home);
    rmdir(dir);
    rmdir(home);

    if (failures) {
        fprintf(stderr, "graphics_prefs_test: %d failures\n", failures);
        return 1;
    }
    printf("graphics_prefs_test: all checks passed\n");
    return 0;
}
