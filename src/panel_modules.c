/*
 * XENUS panel module registry: visibility, ordering and names.
 */
#include "xenus.h"

#include <xenus/config_channels.h>
#include <xenus/panel_modules.h>

#include <stdio.h>
#include <string.h>

static int mod_visible[PANEL_MOD_COUNT];
static int mod_order[PANEL_MOD_COUNT];

static const char *const mod_names[PANEL_MOD_COUNT] = {
    "launcher",
    "window-buttons",
    "workspace-switcher",
    "clock",
    "tray"
};

static const char *const mod_config[PANEL_MOD_COUNT] = {
    "show_launcher",
    "show_windows",
    "show_workspaces",
    "show_clock",
    "show_tray"
};

static int find_module(const char *name)
{
    int i;

    for (i = 0; i < PANEL_MOD_COUNT; i++)
        if (strcmp(mod_names[i], name) == 0)
            return i;
    return -1;
}

void panel_modules_init(void)
{
    int i;

    for (i = 0; i < PANEL_MOD_COUNT; i++) {
        mod_visible[i] = 1;
        mod_order[i] = i;
    }
    panel_modules_reload();
}

void panel_modules_shutdown(void)
{
    panel_modules_init();
}

void panel_modules_reload(void)
{
    char order[256];
    char copy[256];
    char *tok;
    int i, n = 0;
    int seen[PANEL_MOD_COUNT];

    memset(seen, 0, sizeof(seen));
    for (i = 0; i < PANEL_MOD_COUNT; i++) {
        int v = 1;

        if (xenus_channels_ready())
            (void)xenus_channels_get_bool(XENUS_CH_PANEL, mod_config[i], &v);
        mod_visible[i] = v ? 1 : 0;
        mod_order[i] = i;
    }

    if (!xenus_channels_ready())
        return;
    order[0] = '\0';
    if (xenus_channels_get_string(XENUS_CH_PANEL, "modules", order,
                                  sizeof(order)) != XENUS_OK)
        return;
    snprintf(copy, sizeof(copy), "%s", order);
    for (tok = strtok(copy, ", "); tok && n < PANEL_MOD_COUNT;
         tok = strtok(NULL, ", ")) {
        int id = find_module(tok);

        if (id < 0 || seen[id])
            continue;
        mod_order[id] = n++;
        seen[id] = 1;
    }
    /* Any module the user omitted stays visible, after the explicit list. */
    for (i = 0; i < PANEL_MOD_COUNT; i++) {
        if (!seen[i])
            mod_order[i] = n++;
    }
    /* Re-normalise to a dense 0..N-1 ordering. */
    for (i = 0; i < PANEL_MOD_COUNT; i++) {
        int j, rank = 0;

        for (j = 0; j < PANEL_MOD_COUNT; j++)
            if (mod_order[j] < mod_order[i])
                rank++;
        mod_order[i] = rank;
    }
}

int panel_modules_visible(PanelModuleId id)
{
    if (id < 0 || id >= PANEL_MOD_COUNT)
        return 0;
    return mod_visible[id];
}

int panel_modules_order(PanelModuleId id)
{
    if (id < 0 || id >= PANEL_MOD_COUNT)
        return PANEL_MOD_COUNT;
    return mod_order[id];
}

const char *panel_modules_name(PanelModuleId id)
{
    if (id < 0 || id >= PANEL_MOD_COUNT)
        return "?";
    return mod_names[id];
}

int panel_modules_before(PanelModuleId a, PanelModuleId b)
{
    return panel_modules_order(a) < panel_modules_order(b);
}
