#ifndef XENUS_AUTH_SCREEN_H
#define XENUS_AUTH_SCREEN_H

int auth_screen_open(void);
void auth_screen_close(void);
int auth_screen_active(void);
int auth_screen_handle_event(XEvent *ev);
void auth_screen_draw(void);
/* Advance animations; call from the shell event loop while active. */
void auth_screen_tick(void);
/* Milliseconds until the next animation frame, -1 when not active. */
int auth_screen_timeout_ms(void);

#endif
