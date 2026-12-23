/*
 * XENUS PulseAudio bridge for Android/Termux PRoot sessions.
 *
 * Keeps application audio on a loopback-only TCP endpoint with the Termux
 * PulseAudio cookie, instead of the broken proot-distro default
 * PULSE_SERVER=127.0.0.1.  No daemon or background thread belongs to XENUS:
 * the Termux PulseAudio daemon owns Android OpenSL ES output.
 */
#ifndef XENUS_AUDIO_BRIDGE_H
#define XENUS_AUDIO_BRIDGE_H

#ifdef __cplusplus
extern "C" {
#endif

#define XENUS_AUDIO_BRIDGE_HOST   "127.0.0.1"
#define XENUS_AUDIO_BRIDGE_PORT   4713
#define XENUS_AUDIO_BRIDGE_SERVER "tcp:127.0.0.1:4713"

/*
 * Detect Termux, install the loopback-only PulseAudio drop-in and the login
 * profile override, start the Termux PulseAudio daemon when needed and set
 * PULSE_SERVER/PULSE_COOKIE for XENUS and every child application.
 *
 * Call once during startup before applications are spawned.  Returns:
 *   1  bridge ready and listening
 *   0  not an Android/Termux PRoot session (nothing changed)
 *  -1  Termux detected but the bridge could not be prepared/started
 */
int xenus_audio_bridge_init(void);

/* Release module state.  The Termux PulseAudio daemon is intentionally kept
 * running so audio in other Termux/PRoot sessions is not cut off. */
void xenus_audio_bridge_shutdown(void);

/* Human-readable last status (never NULL). */
const char *xenus_audio_bridge_status(void);

/* Endpoint configured for clients, or "" before detection. */
const char *xenus_audio_bridge_server(void);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_AUDIO_BRIDGE_H */
