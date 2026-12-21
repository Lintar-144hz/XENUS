/*
 * XENUS Android API - centralized bridge to Termux:API.
 *
 * One library inside the XENUS process.  No daemon, no thread: submissions
 * fork a short-lived helper and the main poll() loop calls
 * xenus_android_pollfds()/xenus_android_tick().  Nothing here fabricates a
 * service: an unavailable helper, a missing Android permission or an API
 * error is reported as such.  Sensitive services are default-deny (ASK) and
 * require explicit user confirmation through xenus_android_confirm() or a
 * persistent policy change.
 *
 * Communication from Ubuntu PRoot to Termux:API is direct exec of the
 * Termux helper binary (no shell), using a resolved Termux prefix and an
 * environment that exposes the Termux bin directory.  If the PRoot root does
 * not expose that path the helper is reported unavailable.
 */
#ifndef XENUS_ANDROID_API_H
#define XENUS_ANDROID_API_H

#include <stddef.h>
#include <stdint.h>
#include <poll.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XENUS_ANDROID_PATH_MAX   512
#define XENUS_ANDROID_TEXT_MAX   2048
#define XENUS_ANDROID_BODY_MAX   2048
#define XENUS_ANDROID_OUTPUT_MAX 8192
#define XENUS_ANDROID_ERROR_MAX  256
#define XENUS_ANDROID_MAX_REQUESTS 16
#define XENUS_ANDROID_MAX_POLLFDS  48
#define XENUS_ANDROID_DEFAULT_TIMEOUT_MS 4000
#define XENUS_ANDROID_CONSENT_TTL_MS 120000

/* ------------------------------------------------------------ results -- */

enum {
    XENUS_ANDROID_OK = 0,
    XENUS_ANDROID_ERR_ARG = -1,
    XENUS_ANDROID_ERR_STATE = -2,
    XENUS_ANDROID_ERR_UNAVAILABLE = -3,
    XENUS_ANDROID_ERR_BUSY = -4,
    XENUS_ANDROID_ERR_IO = -5
};

typedef enum {
    XENUS_ANDROID_RESULT_SUCCESS = 0,
    XENUS_ANDROID_RESULT_FAILED,
    XENUS_ANDROID_RESULT_TIMEOUT,
    XENUS_ANDROID_RESULT_DENIED,
    XENUS_ANDROID_RESULT_CONSENT_REQUIRED,
    XENUS_ANDROID_RESULT_CANCELLED,
    XENUS_ANDROID_RESULT_UNAVAILABLE
} xenus_android_result_status_t;

typedef enum {
    XENUS_ANDROID_PERM_UNKNOWN = 0,
    XENUS_ANDROID_PERM_GRANTED,
    XENUS_ANDROID_PERM_DENIED
} xenus_android_android_perm_t;

typedef enum {
    XENUS_ANDROID_POLICY_ASK = 0,   /* default for sensitive services */
    XENUS_ANDROID_POLICY_ALLOW,     /* default for non-sensitive services */
    XENUS_ANDROID_POLICY_DENY
} xenus_android_policy_t;

typedef struct {
    int status;                       /* xenus_android_result_status_t */
    int service;                      /* xenus_android_service_t */
    int exit_code;                    /* helper exit status, -1 if none */
    int android_permission;           /* xenus_android_android_perm_t */
    uint64_t duration_ms;
    char output[XENUS_ANDROID_OUTPUT_MAX];
    char error[XENUS_ANDROID_ERROR_MAX];

    /* Parsed common fields (0 when not reported by the service). */
    int battery_percent;
    int battery_status;               /* 0 unknown, 1 charging, 2 discharging,
                                         3 full, 4 not charging */
    int battery_plugged;              /* 1 when plugged, 0 otherwise */
    int volume_percent;
    int volume_muted;
} xenus_android_result_t;

typedef void (*xenus_android_cb_t)(int request_id, int service,
                                   const xenus_android_result_t *result,
                                   void *user);

/* ----------------------------------------------------------- services -- */

typedef enum {
    XENUS_ANDROID_SVC_BATTERY = 0,
    XENUS_ANDROID_SVC_AUDIO_VOLUME,
    XENUS_ANDROID_SVC_AUDIO_PLAYER,
    XENUS_ANDROID_SVC_MICROPHONE,
    XENUS_ANDROID_SVC_NOTIFICATION,
    XENUS_ANDROID_SVC_VIBRATE,
    XENUS_ANDROID_SVC_WIFI_INFO,
    XENUS_ANDROID_SVC_WIFI_SCAN,
    XENUS_ANDROID_SVC_LOCATION,
    XENUS_ANDROID_SVC_CAMERA_INFO,
    XENUS_ANDROID_SVC_CAMERA_PHOTO,
    XENUS_ANDROID_SVC_SENSORS,
    XENUS_ANDROID_SVC_CLIPBOARD_READ,
    XENUS_ANDROID_SVC_CLIPBOARD_WRITE,
    XENUS_ANDROID_SVC_TOAST,
    XENUS_ANDROID_SVC_TORCH,
    XENUS_ANDROID_SVC_TTS,
    XENUS_ANDROID_SVC_BRIGHTNESS,
    XENUS_ANDROID_SVC_TELEPHONY_INFO,
    XENUS_ANDROID_SVC_COUNT
} xenus_android_service_t;

/* Generic actions; the meaning of params->action depends on the service. */
enum {
    XENUS_ANDROID_ACT_DEFAULT = 0,
    XENUS_ANDROID_ACT_GET,
    XENUS_ANDROID_ACT_SET,
    XENUS_ANDROID_ACT_PLAY,
    XENUS_ANDROID_ACT_PAUSE,
    XENUS_ANDROID_ACT_STOP,
    XENUS_ANDROID_ACT_INFO,
    XENUS_ANDROID_ACT_START,
    XENUS_ANDROID_ACT_LIST,
    XENUS_ANDROID_ACT_READ,
    XENUS_ANDROID_ACT_ON,
    XENUS_ANDROID_ACT_OFF
};

typedef struct {
    int action;                        /* XENUS_ANDROID_ACT_* */
    int value;                         /* ms / level / id / percent / count */
    char path[XENUS_ANDROID_PATH_MAX]; /* absolute path for file services */
    char text[XENUS_ANDROID_TEXT_MAX]; /* title / text / sensor name */
    char body[XENUS_ANDROID_BODY_MAX];
    char subtype[48];                  /* stream name */
} xenus_android_params_t;

typedef struct {
    int android;                       /* Android userspace detected */
    int termux;                        /* Termux environment detected */
    int proot;                         /* PRoot detected */
    int helper_found;                  /* any Termux:API helper is usable */
    char helper_dir[XENUS_ANDROID_PATH_MAX]; /* resolved Termux bin dir */
    char helper_error[XENUS_ANDROID_ERROR_MAX];
    int api_app;                       /* 0 unknown, 1 visible, 2 not visible */
    int installed_services;
} xenus_android_env_t;

typedef struct {
    int service;
    const char *id;                    /* stable id, e.g. "battery" */
    const char *label;
    const char *helper;                /* termux-* command */
    const char *android_permission;    /* "" when none is normally needed */
    int sensitive;                     /* requires XENUS user consent */
    int available;                     /* helper exists and executable */
    int policy;                        /* xenus_android_policy_t */
    int android_permission_state;      /* learned from real responses */
    int last_status;                   /* last result status, -1 = never run */
    uint64_t success_count;
    uint64_t failure_count;
    char last_error[XENUS_ANDROID_ERROR_MAX];
} xenus_android_service_info_t;

/* -------------------------------------------------------- lifecycle -- */

/* dir == NULL selects $XENUS_ANDROID_DIR, then $XDG_CONFIG_HOME/xenus/
 * android-api, then $HOME/.config/xenus/android-api. */
int xenus_android_init(const char *dir);
void xenus_android_shutdown(void);
const char *xenus_android_dir(void);

/* Fast filesystem-only re-detection of helpers, platform and app evidence. */
int xenus_android_refresh_detection(void);
const xenus_android_env_t *xenus_android_env(void);
int xenus_android_service_count(void);
int xenus_android_service_get(int service,
                              xenus_android_service_info_t *out);
const char *xenus_android_service_id(int service);
int xenus_android_service_from_id(const char *id);
const char *xenus_android_result_name(int status);
const char *xenus_android_policy_name(int policy);
const char *xenus_android_android_perm_name(int perm);

/* ---------------------------------------------------- permissions -- */

/* Persistent user policy.  Sensitive services default to ASK, others ALLOW. */
int xenus_android_set_policy(int service, int policy);
int xenus_android_get_policy(int service);
int xenus_android_save(void);

/* ------------------------------------------------------- requests -- */

/*
 * Submit a service call.  Returns a positive request id on acceptance.
 * params may be NULL for no-argument services.  The callback is invoked
 * from xenus_android_tick() only, never from inside this call.
 *
 * Sensitive services with policy ASK receive a callback with
 * XENUS_ANDROID_RESULT_CONSENT_REQUIRED first; the caller must resolve it
 * with xenus_android_confirm().  A denied request never forks a helper.
 */
int xenus_android_request(int service, const xenus_android_params_t *params,
                          xenus_android_cb_t cb, void *user);

/* allow != 0 executes the pending request; remember != 0 persists ALLOW
 * (or DENY for allow == 0) for the service. */
int xenus_android_confirm(int request_id, int allow, int remember);
int xenus_android_cancel(int request_id);

/* Override the per-request timeout for tests/diagnostics; 0 = defaults. */
int xenus_android_set_timeout_ms(int ms);

/* Integrate with the single XENUS poll() loop. */
int xenus_android_pollfds(struct pollfd *fds, int max);
int xenus_android_timeout_ms(void);
void xenus_android_tick(void);
int xenus_android_pending_count(void);

/* ------------------------------------------------------- event hook -- */

/* Optional observer for completed requests (desktop shell UI, audit).
 * Called after the request callback, from tick(). */
typedef void (*xenus_android_event_fn_t)(int service, int status,
                                         const xenus_android_result_t *result,
                                         void *user);
void xenus_android_set_event_hook(xenus_android_event_fn_t fn, void *user);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_ANDROID_API_H */
