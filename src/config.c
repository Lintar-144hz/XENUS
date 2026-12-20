/*
 * XENUS - configuration  (~/.config/xenus/config)
 *
 * Format:  key=value     lines starting with '#' are comments
 */
#include "xenus.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

void config_defaults(Config *c)
{
    memset(c, 0, sizeof(*c));

    c->panel_top = 0;                    /* legacy; Harbor shell is fixed:
                                            menu bar top, dock bottom */
    c->panel_height = 28;
    c->border_width = 1;
    c->title_height = 28;
    c->sandbox_memory_mb = 3072;        /* sandbox RAM ceiling (MiB) */
    c->theme = 0;                       /* dark */
    c->accent = 0;                      /* system blue */
    c->animations = 1;
    c->graphics_engine = 0;
    c->graphics_adaptive = 0;
    c->graphics_spatial = 0;
    c->graphics_temporal = 0;
    c->graphics_interpolation = 0;
    c->graphics_pacing = 0;
    c->focus_follows_mouse = 1;
    c->show_clock = 1;
    c->show_tray = 1;
    c->show_desktop_btn = 1;
    c->desktop_apps = 0;
    str_copy(c->clock_format, sizeof(c->clock_format), "%a %d %b  %H:%M");
    str_copy(c->clock_date_format, sizeof(c->clock_date_format), "");
    str_copy(c->terminal, sizeof(c->terminal), "xterm");
    str_copy(c->browser, sizeof(c->browser), "");
    c->font[0] = '\0';

    /* XENUS Harbor palette: dark charcoal, soft white, calm blue-grey.
       Quiet surfaces, one restrained accent, no neon. */
    str_copy(c->s_background, sizeof(c->s_background), "#0b0c10");
    str_copy(c->s_wallpaper_top, sizeof(c->s_wallpaper_top), "#222b46");
    str_copy(c->s_wallpaper_bottom, sizeof(c->s_wallpaper_bottom), "#08090e");
    str_copy(c->s_border_focus, sizeof(c->s_border_focus), "#3c3d46");
    str_copy(c->s_border_unfocus, sizeof(c->s_border_unfocus), "#2a2b31");
    str_copy(c->s_title_bg, sizeof(c->s_title_bg), "#303138");
    str_copy(c->s_title_bg_inactive, sizeof(c->s_title_bg_inactive),
             "#26272d");
    str_copy(c->s_title_fg, sizeof(c->s_title_fg), "#f5f5f7");
    str_copy(c->s_title_fg_inactive, sizeof(c->s_title_fg_inactive),
             "#9a9aa2");
    str_copy(c->s_title_hover, sizeof(c->s_title_hover), "#3a3b43");
    str_copy(c->s_close_hover, sizeof(c->s_close_hover), "#e0443e");
    str_copy(c->s_panel_bg, sizeof(c->s_panel_bg), "#24252c");
    str_copy(c->s_panel_fg, sizeof(c->s_panel_fg), "#f5f5f7");
    str_copy(c->s_btn_active, sizeof(c->s_btn_active), "#3a3b43");
    str_copy(c->s_btn_inactive, sizeof(c->s_btn_inactive), "#2b2c32");
    str_copy(c->s_btn_hover, sizeof(c->s_btn_hover), "#34353c");
    str_copy(c->s_menu_bg, sizeof(c->s_menu_bg), "#24252c");
    str_copy(c->s_menu_fg, sizeof(c->s_menu_fg), "#f2f2f7");
    str_copy(c->s_menu_sel, sizeof(c->s_menu_sel), "#0a84ff");
}

static int to_int(const char *v, int lo, int hi, int fallback)
{
    char *end;
    long n;

    n = strtol(v, &end, 10);
    if (end == v || n < lo || n > hi)
        return fallback;
    return (int)n;
}

static void set_color_str(char *dst, size_t size, const char *v)
{
    if (v[0] == '#')
        str_copy(dst, size, v);
}

static void add_menu_entry(Config *c, const char *v)
{
    const char *sep;
    MenuEntry *e;

    if (c->menu_count >= MAX_MENU_ITEMS)
        return;
    sep = strchr(v, '|');
    if (!sep || sep == v) {
        log_msg("config: ignoring bad menu line '%s'", v);
        return;
    }
    e = &c->menu[c->menu_count];
    str_copy(e->label, sizeof(e->label), v);
    /* cut label at separator */
    {
        size_t len = (size_t)(sep - v);
        if (len >= sizeof(e->label))
            len = sizeof(e->label) - 1;
        memcpy(e->label, v, len);
        e->label[len] = '\0';
    }
    str_copy(e->cmd, sizeof(e->cmd), sep + 1);
    c->menu_count++;
}

int config_load(Config *c, const char *path)
{
    FILE *f;
    char line[600];
    int lineno = 0;

    f = fopen(path, "r");
    if (!f)
        return -1;

    while (fgets(line, sizeof(line), f)) {
        char *s, *eq, *key, *val;

        lineno++;
        s = str_trim(line);
        if (*s == '\0' || *s == '#')
            continue;
        eq = strchr(s, '=');
        if (!eq) {
            log_msg("config %s:%d: missing '='", path, lineno);
            continue;
        }
        *eq = '\0';
        key = str_trim(s);
        val = str_trim(eq + 1);

        if (strcmp(key, "panel") == 0) {
            /* deprecated: kept for old configs, the shell is fixed */
            (void)val;
        } else if (strcmp(key, "sandbox_memory_mb") == 0)
            c->sandbox_memory_mb =
                to_int(val, 128, 131072, c->sandbox_memory_mb);
        else if (strcmp(key, "panel_height") == 0)
            c->panel_height = to_int(val, 16, 64, c->panel_height);
        else if (strcmp(key, "border_width") == 0)
            c->border_width = to_int(val, 0, 8, c->border_width);
        else if (strcmp(key, "focus_follows_mouse") == 0)
            c->focus_follows_mouse = to_int(val, 0, 1, 1);
        else if (strcmp(key, "theme") == 0)
            c->theme = strcmp(val, "light") == 0 ? 1 : 0;
        else if (strcmp(key, "accent") == 0) {
            if (strcmp(val, "silver") == 0)
                c->accent = 1;
            else if (strcmp(val, "graphite") == 0)
                c->accent = 2;
            else
                c->accent = to_int(val, 0, 2, 0);
        } else if (strcmp(key, "animations") == 0)
            c->animations = to_int(val, 0, 1, 1);
        else if (strcmp(key, "graphics_engine") == 0)
            c->graphics_engine = to_int(val, 0, 1, c->graphics_engine);
        else if (strcmp(key, "graphics_adaptive") == 0)
            c->graphics_adaptive = to_int(val, 0, 1, c->graphics_adaptive);
        else if (strcmp(key, "graphics_spatial") == 0)
            c->graphics_spatial = to_int(val, 0, 1, c->graphics_spatial);
        else if (strcmp(key, "graphics_temporal") == 0)
            c->graphics_temporal = to_int(val, 0, 1, c->graphics_temporal);
        else if (strcmp(key, "graphics_interpolation") == 0)
            c->graphics_interpolation =
                to_int(val, 0, 1, c->graphics_interpolation);
        else if (strcmp(key, "graphics_pacing") == 0)
            c->graphics_pacing = to_int(val, 0, 1, c->graphics_pacing);
        else if (strcmp(key, "show_clock") == 0)
            c->show_clock = to_int(val, 0, 1, 1);
        else if (strcmp(key, "title_height") == 0)
            c->title_height = to_int(val, 14, 48, c->title_height);
        else if (strcmp(key, "show_tray") == 0)
            c->show_tray = to_int(val, 0, 1, 1);
        else if (strcmp(key, "show_desktop_btn") == 0)
            c->show_desktop_btn = to_int(val, 0, 1, 1);
        else if (strcmp(key, "desktop_apps") == 0)
            c->desktop_apps = to_int(val, 0, 1, c->desktop_apps);
        else if (strcmp(key, "clock_format") == 0)
            str_copy(c->clock_format, sizeof(c->clock_format), val);
        else if (strcmp(key, "clock_date_format") == 0)
            str_copy(c->clock_date_format, sizeof(c->clock_date_format), val);
        else if (strcmp(key, "browser") == 0)
            str_copy(c->browser, sizeof(c->browser), val);
        else if (strcmp(key, "terminal") == 0)
            str_copy(c->terminal, sizeof(c->terminal), val);
        else if (strcmp(key, "font") == 0)
            str_copy(c->font, sizeof(c->font), val);
        else if (strcmp(key, "wallpaper") == 0)
            str_copy(c->wallpaper, sizeof(c->wallpaper), val);
        else if (strcmp(key, "menu") == 0)
            add_menu_entry(c, val);
        else if (strcmp(key, "background") == 0)
            set_color_str(c->s_background, sizeof(c->s_background), val);
        else if (strcmp(key, "border_focused") == 0)
            set_color_str(c->s_border_focus, sizeof(c->s_border_focus), val);
        else if (strcmp(key, "border_unfocused") == 0)
            set_color_str(c->s_border_unfocus, sizeof(c->s_border_unfocus), val);
        else if (strcmp(key, "panel_bg") == 0)
            set_color_str(c->s_panel_bg, sizeof(c->s_panel_bg), val);
        else if (strcmp(key, "panel_fg") == 0)
            set_color_str(c->s_panel_fg, sizeof(c->s_panel_fg), val);
        else if (strcmp(key, "button_active") == 0)
            set_color_str(c->s_btn_active, sizeof(c->s_btn_active), val);
        else if (strcmp(key, "button_inactive") == 0)
            set_color_str(c->s_btn_inactive, sizeof(c->s_btn_inactive), val);
        else if (strcmp(key, "menu_bg") == 0)
            set_color_str(c->s_menu_bg, sizeof(c->s_menu_bg), val);
        else if (strcmp(key, "menu_fg") == 0)
            set_color_str(c->s_menu_fg, sizeof(c->s_menu_fg), val);
        else if (strcmp(key, "menu_selected") == 0)
            set_color_str(c->s_menu_sel, sizeof(c->s_menu_sel), val);
        else if (strcmp(key, "wallpaper_top") == 0)
            set_color_str(c->s_wallpaper_top, sizeof(c->s_wallpaper_top), val);
        else if (strcmp(key, "wallpaper_bottom") == 0)
            set_color_str(c->s_wallpaper_bottom, sizeof(c->s_wallpaper_bottom),
                          val);
        else if (strcmp(key, "title_bg") == 0)
            set_color_str(c->s_title_bg, sizeof(c->s_title_bg), val);
        else if (strcmp(key, "title_bg_inactive") == 0)
            set_color_str(c->s_title_bg_inactive,
                          sizeof(c->s_title_bg_inactive), val);
        else if (strcmp(key, "title_fg") == 0)
            set_color_str(c->s_title_fg, sizeof(c->s_title_fg), val);
        else if (strcmp(key, "title_fg_inactive") == 0)
            set_color_str(c->s_title_fg_inactive,
                          sizeof(c->s_title_fg_inactive), val);
        else if (strcmp(key, "title_hover") == 0)
            set_color_str(c->s_title_hover, sizeof(c->s_title_hover), val);
        else if (strcmp(key, "title_close_hover") == 0)
            set_color_str(c->s_close_hover, sizeof(c->s_close_hover), val);
        else if (strcmp(key, "button_hover") == 0)
            set_color_str(c->s_btn_hover, sizeof(c->s_btn_hover), val);
        else
            log_msg("config %s:%d: unknown key '%s'", path, lineno, key);
    }

    fclose(f);
    return 0;
}

int config_resolve_colors(Config *c)
{
    c->col_background = parse_color(c->s_background, 0x0b0c10);
    c->col_wallpaper_top = parse_color(c->s_wallpaper_top, 0x222b46);
    c->col_wallpaper_bottom = parse_color(c->s_wallpaper_bottom, 0x08090e);
    c->col_border_focus = parse_color(c->s_border_focus, 0x3c3d46);
    c->col_border_unfocus = parse_color(c->s_border_unfocus, 0x2a2b31);
    c->col_title_bg = parse_color(c->s_title_bg, 0x303138);
    c->col_title_bg_inactive = parse_color(c->s_title_bg_inactive, 0x26272d);
    c->col_title_fg = parse_color(c->s_title_fg, 0xf5f5f7);
    c->col_title_fg_inactive = parse_color(c->s_title_fg_inactive, 0x9a9aa2);
    c->col_title_hover = parse_color(c->s_title_hover, 0x3a3b43);
    c->col_close_hover = parse_color(c->s_close_hover, 0xe0443e);
    c->col_panel_bg = parse_color(c->s_panel_bg, 0x24252c);
    c->col_panel_fg = parse_color(c->s_panel_fg, 0xf5f5f7);
    c->col_btn_active = parse_color(c->s_btn_active, 0x3a3b43);
    c->col_btn_inactive = parse_color(c->s_btn_inactive, 0x2b2c32);
    c->col_btn_hover = parse_color(c->s_btn_hover, 0x34353c);
    c->col_menu_bg = parse_color(c->s_menu_bg, 0x24252c);
    c->col_menu_fg = parse_color(c->s_menu_fg, 0xf2f2f7);
    c->col_menu_sel = parse_color(c->s_menu_sel, 0x0a84ff);
    return 0;
}

void config_add_defaults_menu(Config *c)
{
    int n = 0;

    if (c->menu_count > 0)
        return;

    str_copy(c->menu[n].label, sizeof(c->menu[n].label), "Terminal");
    str_copy(c->menu[n].cmd, sizeof(c->menu[n].cmd), "@terminal");
    n++;
    str_copy(c->menu[n].label, sizeof(c->menu[n].label), "Editor");
    str_copy(c->menu[n].cmd, sizeof(c->menu[n].cmd), "@editor");
    n++;
    str_copy(c->menu[n].label, sizeof(c->menu[n].label), "Files");
    str_copy(c->menu[n].cmd, sizeof(c->menu[n].cmd), "@files");
    n++;
    str_copy(c->menu[n].label, sizeof(c->menu[n].label), "Web Browser");
    str_copy(c->menu[n].cmd, sizeof(c->menu[n].cmd), "@browser");
    n++;
    str_copy(c->menu[n].label, sizeof(c->menu[n].label), "Control Panel");
    str_copy(c->menu[n].cmd, sizeof(c->menu[n].cmd), "@control-settings");
    n++;
    str_copy(c->menu[n].label, sizeof(c->menu[n].label), "System Center");
    str_copy(c->menu[n].cmd, sizeof(c->menu[n].cmd), "@system");
    n++;
    str_copy(c->menu[n].label, sizeof(c->menu[n].label), "Notifications");
    str_copy(c->menu[n].cmd, sizeof(c->menu[n].cmd), "@notifications");
    n++;
    c->menu_count = n;
}

/*
 * Apply a complete, coherent palette.  The dark palette is the original
 * Harbor set; the light palette keeps the same charcoal/silver discipline
 * with paper surfaces.  Explicit colours in the config are replaced when
 * the user switches theme, which is exactly what the Control Panel offers.
 */
void config_apply_theme(Config *c, int light)
{
    c->theme = light ? 1 : 0;
    if (!light) {
        str_copy(c->s_background, sizeof(c->s_background), "#0b0c10");
        str_copy(c->s_wallpaper_top, sizeof(c->s_wallpaper_top), "#222b46");
        str_copy(c->s_wallpaper_bottom, sizeof(c->s_wallpaper_bottom),
                 "#08090e");
        str_copy(c->s_border_focus, sizeof(c->s_border_focus), "#3c3d46");
        str_copy(c->s_border_unfocus, sizeof(c->s_border_unfocus), "#2a2b31");
        str_copy(c->s_title_bg, sizeof(c->s_title_bg), "#303138");
        str_copy(c->s_title_bg_inactive, sizeof(c->s_title_bg_inactive),
                 "#26272d");
        str_copy(c->s_title_fg, sizeof(c->s_title_fg), "#f5f5f7");
        str_copy(c->s_title_fg_inactive, sizeof(c->s_title_fg_inactive),
                 "#9a9aa2");
        str_copy(c->s_title_hover, sizeof(c->s_title_hover), "#3a3b43");
        str_copy(c->s_close_hover, sizeof(c->s_close_hover), "#e0443e");
        str_copy(c->s_panel_bg, sizeof(c->s_panel_bg), "#24252c");
        str_copy(c->s_panel_fg, sizeof(c->s_panel_fg), "#f5f5f7");
        str_copy(c->s_btn_active, sizeof(c->s_btn_active), "#3a3b43");
        str_copy(c->s_btn_inactive, sizeof(c->s_btn_inactive), "#2b2c32");
        str_copy(c->s_btn_hover, sizeof(c->s_btn_hover), "#34353c");
        str_copy(c->s_menu_bg, sizeof(c->s_menu_bg), "#24252c");
        str_copy(c->s_menu_fg, sizeof(c->s_menu_fg), "#f2f2f7");
    } else {
        str_copy(c->s_background, sizeof(c->s_background), "#ececef");
        str_copy(c->s_wallpaper_top, sizeof(c->s_wallpaper_top), "#f7f8fa");
        str_copy(c->s_wallpaper_bottom, sizeof(c->s_wallpaper_bottom),
                 "#d9dde5");
        str_copy(c->s_border_focus, sizeof(c->s_border_focus), "#b8bcc6");
        str_copy(c->s_border_unfocus, sizeof(c->s_border_unfocus),
                 "#d2d5dc");
        str_copy(c->s_title_bg, sizeof(c->s_title_bg), "#f2f3f5");
        str_copy(c->s_title_bg_inactive, sizeof(c->s_title_bg_inactive),
                 "#e6e7ea");
        str_copy(c->s_title_fg, sizeof(c->s_title_fg), "#1c1c1e");
        str_copy(c->s_title_fg_inactive, sizeof(c->s_title_fg_inactive),
                 "#6e6e73");
        str_copy(c->s_title_hover, sizeof(c->s_title_hover), "#e4e5e9");
        str_copy(c->s_close_hover, sizeof(c->s_close_hover), "#e0443e");
        str_copy(c->s_panel_bg, sizeof(c->s_panel_bg), "#f4f5f7");
        str_copy(c->s_panel_fg, sizeof(c->s_panel_fg), "#1c1c1e");
        str_copy(c->s_btn_active, sizeof(c->s_btn_active), "#dfe2e8");
        str_copy(c->s_btn_inactive, sizeof(c->s_btn_inactive), "#eceef1");
        str_copy(c->s_btn_hover, sizeof(c->s_btn_hover), "#e7e9ed");
        str_copy(c->s_menu_bg, sizeof(c->s_menu_bg), "#fbfbfd");
        str_copy(c->s_menu_fg, sizeof(c->s_menu_fg), "#1c1c1e");
    }
    config_apply_accent(c, c->accent);
    config_resolve_colors(c);
}

void config_apply_accent(Config *c, int accent)
{
    if (accent < 0 || accent > 2)
        accent = 0;
    c->accent = accent;
    if (accent == 1)
        str_copy(c->s_menu_sel, sizeof(c->s_menu_sel), "#c7c9d1");
    else if (accent == 2)
        str_copy(c->s_menu_sel, sizeof(c->s_menu_sel), "#8e8e93");
    else
        str_copy(c->s_menu_sel, sizeof(c->s_menu_sel), "#0a84ff");
    config_resolve_colors(c);
}

/* Rewrite or append a single key without touching any other config line. */
int config_set_value(const char *key, const char *value)
{
    char line[640];
    char tmp[600];
    FILE *in, *out;
    int replaced = 0;
    size_t keylen;

    if (!key || !*key || !value || !cfg.config_path[0])
        return -1;
    keylen = strlen(key);
    /* Guard the line[keylen] probe below: a caller-supplied key longer than
       the read buffer must never index outside it. */
    if (keylen >= sizeof(line))
        return -1;
    snprintf(tmp, sizeof(tmp), "%s.tmp", cfg.config_path);
    in = fopen(cfg.config_path, "r");
    out = fopen(tmp, "w");
    if (!out) {
        if (in)
            fclose(in);
        return -1;
    }
    if (in) {
        while (fgets(line, sizeof(line), in)) {
            if (strncmp(line, key, keylen) == 0 && line[keylen] == '=') {
                fprintf(out, "%s=%s\n", key, value);
                replaced = 1;
            } else {
                fputs(line, out);
            }
        }
        fclose(in);
    }
    if (!replaced)
        fprintf(out, "%s=%s\n", key, value);
    fclose(out);
    if (rename(tmp, cfg.config_path) != 0) {
        unlink(tmp);
        return -1;
    }
    return 0;
}
