/*
 * Wallpaper manager tests: Rust header validation, geometry, per-workspace
 * persistence, mode selection and refusal of invalid images.
 */
#include "../src/xenus.h"
#include <xenus/config_channels.h>
#include <xenus/wallpaper.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

Config cfg;
Xenus sc;

extern int xenus_wallpaper_mode(const char *name);
extern int xenus_wallpaper_geometry(int mode, int iw, int ih, int sw, int sh,
                                    int *x, int *y, int *w, int *h);

static int fails;
static int test_ws;
static int spawned;

int workspace_current(void) { return test_ws; }
int workspace_count(void) { return XENUS_WORKSPACES; }
int apps_have(const char *name) { (void)name; return 1; }
void spawn(const char *cmd) { (void)cmd; spawned++; }
void shell_quote(char *out, size_t size, const char *s)
{
    snprintf(out, size, "'%s'", s ? s : "");
}

#define CHECK(cond, msg) do { \
    if (!(cond)) { printf("FAIL: %s\n", msg); fails++; } \
    else printf("ok: %s\n", msg); \
} while (0)

static int write_png(const char *path, unsigned w, unsigned h)
{
    unsigned char b[32] = {
        0x89, 'P', 'N', 'G', 0x0d, 0x0a, 0x1a, 0x0a,
        0, 0, 0, 13, 'I', 'H', 'D', 'R'
    };
    FILE *f = fopen(path, "wb");

    if (!f)
        return -1;
    b[16] = (unsigned char)(w >> 24);
    b[17] = (unsigned char)(w >> 16);
    b[18] = (unsigned char)(w >> 8);
    b[19] = (unsigned char)w;
    b[20] = (unsigned char)(h >> 24);
    b[21] = (unsigned char)(h >> 16);
    b[22] = (unsigned char)(h >> 8);
    b[23] = (unsigned char)h;
    fwrite(b, 1, sizeof(b), f);
    fclose(f);
    return 0;
}

int main(void)
{
    char dir[] = "/tmp/xenus-wallpaper-XXXXXX";
    char user[256], img[300], bad[300], got[512];
    unsigned char junk[8] = { 1, 2, 3, 4, 5, 6, 7, 8 };
    int w = 0, h = 0, x, y, dw, dh;
    FILE *f;

    if (!mkdtemp(dir))
        return 1;
    snprintf(user, sizeof(user), "%s/config", dir);
    snprintf(img, sizeof(img), "%s/wall.png", dir);
    snprintf(bad, sizeof(bad), "%s/bad.png", dir);
    write_png(img, 100, 50);
    f = fopen(bad, "wb");
    fwrite(junk, 1, sizeof(junk), f);
    fclose(f);

    CHECK(wallpaper_validate(img, &w, &h) == 0 && w == 100 && h == 50,
          "Rust probe reads PNG dimensions");
    CHECK(wallpaper_validate(bad, NULL, NULL) == -2,
          "invalid image header rejected");
    CHECK(wallpaper_validate("/nonexistent/x.png", NULL, NULL) == -1,
          "unreadable image rejected");
    CHECK(xenus_wallpaper_mode("stretch") == XENUS_WALL_STRETCH,
          "mode names map to renderer modes");
    CHECK(xenus_wallpaper_mode("zoom") == -1, "unknown mode rejected");

    CHECK(xenus_wallpaper_geometry(XENUS_WALL_FILL, 100, 50, 200, 200,
                                   &x, &y, &dw, &dh) == 0 &&
              x == -100 && y == 0 && dw == 400 && dh == 200,
          "fill geometry covers the screen");
    CHECK(xenus_wallpaper_geometry(XENUS_WALL_FIT, 100, 50, 200, 200,
                                   &x, &y, &dw, &dh) == 0 &&
              x == 0 && y == 50 && dw == 200 && dh == 100,
          "fit geometry stays inside the screen");
    CHECK(xenus_wallpaper_geometry(XENUS_WALL_CENTER, 100, 50, 200, 200,
                                   &x, &y, &dw, &dh) == 0 &&
              x == 50 && y == 75 && dw == 100 && dh == 50,
          "center geometry preserves size");
    CHECK(xenus_wallpaper_geometry(XENUS_WALL_STRETCH, 100, 50, 200, 200,
                                   &x, &y, &dw, &dh) == 0 &&
              x == 0 && y == 0 && dw == 200 && dh == 200,
          "stretch geometry fills the screen");

    CHECK(xenus_channels_init("/nonexistent/xenus/config", user) == XENUS_OK,
          "channels init");
    CHECK(xenus_channels_load() == XENUS_OK, "channels load");

    test_ws = 0;
    CHECK(wallpaper_set(bad) != 0, "manager refuses an invalid wallpaper");
    CHECK(xenus_channels_get_string(XENUS_CH_WALLPAPER, "image", got,
                                    sizeof(got)) == XENUS_OK && !got[0],
          "invalid image was not persisted");

    CHECK(wallpaper_set(img) == 0 && spawned == 1,
          "valid wallpaper persisted and applied through feh");
    CHECK(xenus_channels_get_string(XENUS_CH_WALLPAPER, "image", got,
                                    sizeof(got)) == XENUS_OK &&
              strcmp(got, img) == 0, "global image stored");

    CHECK(xenus_channels_set_bool(XENUS_CH_WALLPAPER, "per_workspace", 1) ==
              XENUS_OK, "enable per-workspace wallpapers");
    test_ws = 2;
    CHECK(wallpaper_set(img) == 0, "set workspace 2 wallpaper");
    CHECK(xenus_channels_get_string(XENUS_CH_WALLPAPER, "workspace2", got,
                                    sizeof(got)) == XENUS_OK &&
              strcmp(got, img) == 0, "workspace2 image stored");

    CHECK(wallpaper_set_mode_name("center") == 0, "set center mode");
    CHECK(wallpaper_current_mode() == XENUS_WALL_CENTER,
          "current mode updated");
    CHECK(wallpaper_clear() == 0, "clear wallpaper");
    CHECK(xenus_channels_get_string(XENUS_CH_WALLPAPER, "workspace2", got,
                                    sizeof(got)) == XENUS_OK && !got[0],
          "cleared workspace image");

    xenus_channels_shutdown();
    unlink(img);
    unlink(bad);
    unlink(user);
    rmdir(dir);
    printf("%s: %d failure(s)\n", fails ? "FAILED" : "PASSED", fails);
    return fails ? 1 : 0;
}
