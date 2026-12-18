# Graph Report - xenus  (2026-12-12)

## Corpus Check
- cluster-only mode — file stats not available

## Summary
- 3525 nodes · 10986 edges · 113 communities (105 shown, 8 thin omitted)
- Extraction: 80% EXTRACTED · 20% INFERRED · 0% AMBIGUOUS · INFERRED: 2231 edges (avg confidence: 0.84)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `2dd05688`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- config_manager.c
- wm.c
- notify.rs
- ucore/src/util.rs
- x11.rs
- auth.c
- auth_screen.c
- scanner.c
- settings.c
- cleanup
- runner.rs
- fm.c
- bios_ui.c
- types.rs
- net.c
- ui.c
- dock.c
- config.rs
- ui_mix
- tray.rs
- launcher.c
- cstr_len
- bios_config.c
- api_event.rs
- main.rs
- motion.c
- handle_key_press
- desktop.c
- sandbox.c
- core
- ui_round_fill
- security.h
- session.c
- clipboard.rs
- draw_overview
- bluetooth_linux.c
- api_test.c
- fsops.rs
- sg_draw
- session.rs
- core.c
- log_msg
- plugin.h
- st_action
- panel.rs
- desktop/src/util.rs
- manager.c
- string
- bluetooth.c
- focus_track
- bait.c
- settings.rs
- ucore.h
- process.rs
- hal_module_get_info
- ffi.rs
- main
- notification_service.c
- window.c
- overview.c
- fcntl
- audio.c
- event.h
- mirage.c
- notification_center.c
- security_test.c
- resource.c
- system.rs
- dialog.rs
- run_tests.sh
- run_tests_asan.sh
- run_tests_ubsan.sh
- desktop/src/wallpaper.rs
- events.rs
- cache.c
- audio_android.c
- bios_backend.c
- audio_linux.c
- ucore/src/wallpaper.rs
- xenus-recovery.py
- panel_update
- apps.rs
- Atom
- api/config.c
- bios.h
- state.rs
- msgbox_show
- gpu.c
- hal_smoke.c
- capability.c
- input.c
- str_copy
- xenus.h
- bluetooth_android.c
- xenus_event
- cstring
- common.c
- stddef
- bugfix_verify.sh
- xenus_plugin_info
- xenus_window_attrs
- install_test.sh
- bios_ui_test.sh
- shoot2.sh
- shoot.sh
- round_draw
- fs_test.sh
- xenus-desktop
- xenus-installer
- xenus-ucore
- Global<T>
- Global<T>

## God Nodes (most connected - your core abstractions)
1. `panel_update()` - 79 edges
2. `main()` - 61 edges
3. `ui_mix()` - 55 edges
4. `handle_key_press()` - 55 edges
5. `Display` - 55 edges
6. `Window` - 53 edges
7. `sg_draw()` - 49 edges
8. `str_copy()` - 48 edges
9. `ui_round_fill()` - 47 edges
10. `log_msg()` - 45 edges

## Surprising Connections (you probably didn't know these)
- `test_bait_mirage()` --calls--> `xenus_mirage_count()`  [INFERRED]
  tests/security_test.c → src/security/mirage.c
- `main()` --calls--> `xenus_event_dispatch()`  [INFERRED]
  tests/config_channels_test.c → src/api/event.c
- `main()` --calls--> `xenus_event_subscribe()`  [INFERRED]
  tests/config_channels_test.c → src/api/event.c
- `main()` --calls--> `xenus_channels_get_bool()`  [INFERRED]
  tests/config_channels_test.c → src/config_channels.c
- `main()` --calls--> `xenus_channels_get_string()`  [INFERRED]
  tests/config_channels_test.c → src/config_channels.c

## Import Cycles
- 1-file cycle: `rust/ucore/src/util.rs -> rust/ucore/src/util.rs`

## Communities (113 total, 8 thin omitted)

### Community 0 - "config_manager.c"
Cohesion: 0.07
Nodes (105): xenus_cfg_entry_t, xenus_cfg_source_t, xenus_cfg_spec_t, xenus_cfg_type_t, xenus_config_manager_t, define_channels(), xenus_channels_error(), xenus_channels_get() (+97 more)

### Community 1 - "wm.c"
Cohesion: 0.08
Nodes (64): desk_drag(), dock_client_anchor(), selfdrag_window(), start_drag(), dispatch(), motion_mix(), panel_motion(), clamp_to_desktop() (+56 more)

### Community 2 - "notify.rs"
Cohesion: 0.06
Nodes (52): authenticate(), available(), build_message(), BUS_NAME, BUS_PATH, call_blocking(), connect_bus(), emit_signal() (+44 more)

### Community 3 - "ucore/src/util.rs"
Cohesion: 0.06
Nodes (60): access(), access_ok(), c_array_to_vec(), clock_gettime(), CLOCK_MONOTONIC, close(), closedir(), contains() (+52 more)

### Community 4 - "x11.rs"
Cohesion: 0.10
Nodes (67): draw(), open(), BUTTON1_MASK, BUTTON_PRESS, CLIENT_MESSAGE, CONFIGURE_NOTIFY, CONTROL_MASK, CURRENT_TIME (+59 more)

### Community 5 - "auth.c"
Cohesion: 0.09
Nodes (62): auth_clear_failures(), auth_ct_equal(), auth_fail_path(), auth_generate_recovery_key(), auth_hash_valid(), auth_load_failures(), auth_now_ms(), auth_password_ok() (+54 more)

### Community 6 - "auth_screen.c"
Cohesion: 0.09
Nodes (59): auth_caret_on(), auth_layout(), auth_now_ms(), auth_screen_close(), auth_screen_draw(), auth_screen_handle_event(), auth_screen_open(), auth_screen_tick() (+51 more)

### Community 7 - "scanner.c"
Cohesion: 0.07
Nodes (59): xenus_scan_mode_t, xenus_scan_result_t, xenus_security_pending(), xenus_security_pump(), xenus_security_watch_fd(), acc_add(), cache_clear(), cache_drop() (+51 more)

### Community 8 - "settings.c"
Cohesion: 0.11
Nodes (53): settings_button(), settings_close(), settings_expose(), settings_key(), settings_motion(), settings_open(), settings_redraw(), settings_toggle() (+45 more)

### Community 9 - "cleanup"
Cohesion: 0.06
Nodes (48): control_center_cleanup(), desktop_cleanup(), fm_cleanup(), cleanup(), motion_shutdown(), notification_center_cleanup(), overview_cleanup(), xenus_security_shutdown() (+40 more)

### Community 10 - "runner.rs"
Cohesion: 0.08
Nodes (57): push_i32(), access(), close(), dup2(), EINTR, ERR_ARG, ERR_EMPTY, ERR_EXEC (+49 more)

### Community 11 - "fm.c"
Cohesion: 0.10
Nodes (53): fm_button(), fm_cache_sync(), fm_cd(), fm_cd_parent(), fm_close_done(), fm_ctx_activate(), fm_ctx_show(), fm_delete_sel() (+45 more)

### Community 12 - "bios_ui.c"
Cohesion: 0.09
Nodes (51): xenus_bios_engine_touch(), activate_row(), adjust_boot(), alloc_color(), android_available(), android_desc(), android_flag(), android_label() (+43 more)

### Community 13 - "types.rs"
Cohesion: 0.04
Nodes (55): xenus_core_load(), xenus_core_log_entries(), xenus_core_process_launched(), entries(), launched(), CORE_DOWN, CORE_RUNNING, CORE_STARTING (+47 more)

### Community 14 - "net.c"
Cohesion: 0.11
Nodes (52): xenus_net_addr_t, xenus_net_config_t, xenus_net_family_t, xenus_net_info_t, add_nameserver(), addr_from_text(), discover_nameservers(), dns_build_query() (+44 more)

### Community 15 - "ui.c"
Cohesion: 0.09
Nodes (50): cc_icon_wifi(), ov_paint(), st_icon(), draw_text_bold(), draw_text_clip_font(), draw_text_font(), draw_text_mono(), draw_text_small() (+42 more)

### Community 16 - "dock.c"
Cohesion: 0.09
Nodes (42): app_initial(), dock_anim_step(), dock_anim_target(), dock_anim_to(), dock_animations_changed(), dock_button_press(), dock_close_hit(), dock_close_item() (+34 more)

### Community 17 - "config.rs"
Cohesion: 0.10
Nodes (47): bind(), boolean(), build_specs(), CfgSpec, channels(), choice(), DISPLAY_SPECS, free_specs() (+39 more)

### Community 18 - "ui_mix"
Cohesion: 0.11
Nodes (46): config_set_value(), cc_action(), cc_apply_accent(), cc_apply_theme(), cc_bold(), cc_draw(), cc_hit(), cc_hit_at() (+38 more)

### Community 19 - "tray.rs"
Cohesion: 0.09
Nodes (42): cleanup(), count(), dock(), dpy_ptr(), handle_event(), init(), is_available(), layout() (+34 more)

### Community 20 - "launcher.c"
Cohesion: 0.09
Nodes (42): dock_context_menu(), app_icon_kind(), cmd_draw(), cmd_expose(), cmd_hide(), cmd_key(), cmd_run_line(), cmd_submit() (+34 more)

### Community 21 - "cstr_len"
Cohesion: 0.10
Nodes (42): xenus_core_brightness_set(), xenus_core_hardware(), xenus_core_services(), xenus_core_volume_set(), airplane_set(), bluetooth_set(), brightness_set(), CMD_TIMEOUT (+34 more)

### Community 22 - "bios_config.c"
Cohesion: 0.14
Nodes (46): xenus_bios_config_t, xenus_bios_engine_t, add_issue(), backup_name_match(), config_home(), copy_file(), copy_str(), load_runtime() (+38 more)

### Community 23 - "api_event.rs"
Cohesion: 0.10
Nodes (39): ApiBus, ApiEvent, ApiEventFn, ApiSub, bus(), BUS, ERR_ARG, ERR_FULL (+31 more)

### Community 24 - "main.rs"
Cohesion: 0.13
Nodes (35): absolute(), build_items(), checked_destination(), cmd_install(), cmd_status(), cmd_uninstall(), copy_atomic(), fail() (+27 more)

### Community 25 - "motion.c"
Cohesion: 0.10
Nodes (31): dock_app_anchor(), menu_hide(), popup_slide_in(), slide_step(), clamp01(), motion_cancel(), motion_cancel_owner(), motion_ease() (+23 more)

### Community 26 - "handle_key_press"
Cohesion: 0.11
Nodes (35): control_center_hide(), control_center_open(), control_center_toggle(), control_center_window(), desk_hit(), desk_icon_menu(), desktop_button(), desktop_motion() (+27 more)

### Community 27 - "desktop.c"
Cohesion: 0.11
Nodes (39): bottom_limit(), cell_taken(), clamp_pos(), desk_clear(), desk_clear_all(), desk_draw_glyph(), desk_draw_label(), desk_kind_color() (+31 more)

### Community 28 - "sandbox.c"
Cohesion: 0.08
Nodes (32): xenus_notification, body, id, time_ms, title, xenus_sandbox_tier_t, apply_rlimits(), copy_file() (+24 more)

### Community 29 - "core"
Cohesion: 0.11
Nodes (34): emit(), log_dnd(), xenus_core_dnd_get(), xenus_core_module_register(), xenus_core_modules(), bios_enabled(), dnd_get(), dnd_set() (+26 more)

### Community 30 - "ui_round_fill"
Cohesion: 0.17
Nodes (37): content_w(), content_x(), line_color(), muted(), sc_bold(), sc_btn(), sc_btn_at(), sc_card() (+29 more)

### Community 31 - "security.h"
Cohesion: 0.05
Nodes (41): xenus_audit_entry, detail, event, risk, subject, time_ms, xenus_audit_event_t, xenus_capability_t (+33 more)

### Community 32 - "session.c"
Cohesion: 0.08
Nodes (29): client_supports_delete(), collect_dir(), command_basename(), command_matches(), ensure_parent(), list_has(), read_autostart(), read_state() (+21 more)

### Community 33 - "clipboard.rs"
Cohesion: 0.11
Nodes (32): cleanup(), CLIP, ClipboardState, copy_paste_error(), get(), handle_clear(), handle_event(), handle_notify() (+24 more)

### Community 34 - "draw_overview"
Cohesion: 0.26
Nodes (38): baseline_in(), collect_validation(), content_top(), content_w(), content_x(), copy_str(), draw_all(), draw_android() (+30 more)

### Community 35 - "bluetooth_linux.c"
Cohesion: 0.11
Nodes (26): bt_adapter_get(), bt_get_powered(), bt_probe(), bt_set_discovery(), bt_set_powered(), map_open_error(), resolve_rfkill_indexes(), rf_find() (+18 more)

### Community 36 - "api_test.c"
Cohesion: 0.09
Nodes (29): xenus_app_info_t, xenus_service_fn, xenus_log_sink_t, xenus_status_t, xenus_notification_t, clear_services(), register_builtins(), svc_config_get() (+21 more)

### Community 37 - "fsops.rs"
Cohesion: 0.15
Nodes (32): cancelled(), clear_error(), copy(), copy_file(), copy_tree(), delete(), devices(), errno_code() (+24 more)

### Community 38 - "sg_draw"
Cohesion: 0.11
Nodes (30): xenus_audit_entry_t, event_ok(), xenus_audit_clear(), xenus_audit_count(), xenus_audit_event_name(), xenus_audit_get(), xenus_audit_total(), security_gui_button() (+22 more)

### Community 39 - "session.rs"
Cohesion: 0.12
Nodes (31): AutostartEntry, clear(), collect_autostart(), desktop_matches(), grant_consent(), load(), MAX_APPS, parse_autostart() (+23 more)

### Community 40 - "core.c"
Cohesion: 0.11
Nodes (30): xenus_decision_t, xenus_security_features_t, copy_resolved(), first_word(), resolve_default_dir(), resolve_target(), trust_slot(), xenus__ensure() (+22 more)

### Community 41 - "log_msg"
Cohesion: 0.15
Nodes (31): apps_browser(), apps_editor(), apps_file_kind(), apps_filemanager(), apps_free(), apps_have(), apps_imageviewer(), apps_mediaplayer() (+23 more)

### Community 42 - "plugin.h"
Cohesion: 0.08
Nodes (24): xenus_api, xenus_api_t, version_major, version_minor, xenus_app_info, author, description, name (+16 more)

### Community 43 - "st_action"
Cohesion: 0.15
Nodes (29): xenus_channels_get_bool(), xenus_channels_get_string(), xenus_channels_ready(), xenus_channels_save(), xenus_channels_set_string(), panel_modules_reload(), st_action(), st_apply_panel_height() (+21 more)

### Community 44 - "panel.rs"
Cohesion: 0.13
Nodes (25): clock_text(), Layout, layout(), LAYOUT, localtime_r(), module_visible(), MODULES, MONTHS (+17 more)

### Community 45 - "desktop/src/util.rs"
Cohesion: 0.08
Nodes (17): autostart_dirs(), bytes_to_string(), config_home(), cstr_len(), data_home(), ensure_parent(), home(), PATH_MAX (+9 more)

### Community 46 - "manager.c"
Cohesion: 0.17
Nodes (29): xenus_logf(), xenus_loader_close(), xenus_loader_stop(), drop_caps(), fail_entry(), find_path(), path_is_listed(), plugin_subject() (+21 more)

### Community 47 - "string"
Cohesion: 0.13
Nodes (9): hal_parse_u64_hex(), hal_read_text_file(), command_exists(), display_ready(), executable(), find_bios(), main(), sleep_ms() (+1 more)

### Community 48 - "bluetooth.c"
Cohesion: 0.16
Nodes (25): hal_audio_module_reset(), ensure_ready(), hal_bluetooth_adapter_count(), hal_bluetooth_available(), hal_bluetooth_capabilities(), hal_bluetooth_get_adapter(), hal_bluetooth_get_powered(), hal_bluetooth_module_init() (+17 more)

### Community 49 - "focus_track"
Cohesion: 0.13
Nodes (28): dock_destroy(), dock_reserved(), fm_hide(), display_app_name(), panel_destroy(), panel_expose(), panel_reconfigure(), panel_reserved() (+20 more)

### Community 50 - "bait.c"
Cohesion: 0.15
Nodes (26): alloc_entry(), audit_with_meta(), dummy_for(), ensure_dir(), find_by_path(), leaf_ok(), mode_for(), proc_comm() (+18 more)

### Community 51 - "settings.rs"
Cohesion: 0.17
Nodes (24): xenus_desktop_config_error(), blank_snapshot(), collect(), copy_c(), Hardware, NAME_LEN, refresh(), SettingsSnapshot (+16 more)

### Community 52 - "ucore.h"
Cohesion: 0.08
Nodes (22): xenus_core_app_t, xenus_core_event_cb, xenus_core_event_t, xenus_core_hardware_t, xenus_core_launch_t, xenus_core_load_t, xenus_core_log_entry_t, xenus_core_meminfo_t (+14 more)

### Community 53 - "process.rs"
Cohesion: 0.15
Nodes (28): xenus_core_process_action(), xenus_core_process_get(), xenus_core_process_is_critical(), xenus_core_processes(), action(), action_name(), get(), hist_lookup() (+20 more)

### Community 54 - "hal_module_get_info"
Cohesion: 0.12
Nodes (12): hal_audio_backend_name(), hal_bluetooth_backend_name(), hal_gpu_backend_name(), hal_is_inited(), hal_module_available(), hal_module_enabled(), hal_module_get_info(), hal_status_str() (+4 more)

### Community 55 - "ffi.rs"
Cohesion: 0.10
Nodes (25): bytes(), xenus_core_airplane_set(), xenus_core_bluetooth_set(), xenus_core_config_path(), xenus_core_dnd_set(), xenus_core_event_emit(), xenus_core_init(), xenus_core_log_clear() (+17 more)

### Community 56 - "main"
Cohesion: 0.12
Nodes (22): auth_screen_active(), dock_tick(), acquire_lock(), event_loop(), main(), on_xerror(), runner_cli(), runner_usage() (+14 more)

### Community 57 - "notification_service.c"
Cohesion: 0.16
Nodes (16): notification_service_status(), notification_service_stop(), notification_service_tick(), ns_default_timeout_ms(), ns_filter(), ns_find(), ns_handle_capabilities(), ns_handle_close() (+8 more)

### Community 58 - "window.c"
Cohesion: 0.17
Nodes (20): xenus_window, xenus_window_attrs_t, xenus_window_t, api_xerror(), check_win(), find_slot(), translate(), window_of() (+12 more)

### Community 59 - "overview.c"
Cohesion: 0.15
Nodes (21): dock_raise(), ov_close_done(), ov_cols(), ov_create_background(), ov_hide_background(), ov_item_for(), ov_open_done(), ov_push_child() (+13 more)

### Community 60 - "fcntl"
Cohesion: 0.11
Nodes (13): hal_is_android(), hal_backend_audio_android(), android_gpu_count(), android_gpu_get(), android_gpu_probe(), fill_node_info(), hal_backend_gpu_android(), open_gpu_node() (+5 more)

### Community 61 - "audio.c"
Cohesion: 0.18
Nodes (20): ensure_ready(), hal_audio_available(), hal_audio_capabilities(), hal_audio_device_count(), hal_audio_get_device(), hal_audio_get_master_volume(), hal_audio_get_muted(), hal_audio_module_init() (+12 more)

### Community 62 - "event.h"
Cohesion: 0.16
Nodes (22): xenus_event_fn, xenus_event_t, xenus_event_type_t, xenus_event_clear(), xenus_event_dispatch(), xenus_event_now_ms(), xenus_event_pending(), xenus_event_post() (+14 more)

### Community 63 - "mirage.c"
Cohesion: 0.13
Nodes (21): xenus_mirage_kind_t, sg_toggle_mirage(), audit_with_meta(), find_entry(), is_escape_op(), is_modify_op(), name_ok(), proc_comm() (+13 more)

### Community 64 - "notification_center.c"
Cohesion: 0.16
Nodes (19): xenus_notify_total(), nc_action(), nc_age(), nc_draw(), nc_hit(), nc_hit_at(), nc_line(), nc_load() (+11 more)

### Community 65 - "security_test.c"
Cohesion: 0.17
Nodes (21): xenus_bait_kind_t, xenus_security_stats(), xenus_feature_state_name(), xenus_security_db_info(), child_run(), copy_file(), count_event(), exists() (+13 more)

### Community 66 - "resource.c"
Cohesion: 0.14
Nodes (19): xenus_resource_limits, cpu_seconds, fsize_bytes, nofile, nproc, ram_bytes, xenus_resource_limits_t, wall_seconds (+11 more)

### Community 67 - "system.rs"
Cohesion: 0.21
Nodes (23): xenus_core_sysinfo(), system(), count_proc_entries(), cpu_idle_ticks(), cpu_total_ticks(), detect_platform(), info_ptr(), load() (+15 more)

### Community 68 - "dialog.rs"
Cohesion: 0.19
Nodes (17): activate(), Button, button_labels(), cleanup(), close(), DIALOG, DialogState, DIM (+9 more)

### Community 69 - "run_tests.sh"
Cohesion: 0.19
Nodes (21): active(), bad(), chan(), check(), DISPLAY, dock_icon(), dock_win(), geom_h() (+13 more)

### Community 70 - "run_tests_asan.sh"
Cohesion: 0.19
Nodes (21): active(), bad(), chan(), check(), DISPLAY, dock_icon(), dock_win(), geom_h() (+13 more)

### Community 71 - "run_tests_ubsan.sh"
Cohesion: 0.19
Nodes (21): active(), bad(), chan(), check(), DISPLAY, dock_icon(), dock_win(), geom_h() (+13 more)

### Community 72 - "desktop/src/wallpaper.rs"
Cohesion: 0.20
Nodes (18): MODE_CENTER, MODE_FILL, MODE_FIT, mode_index(), mode_name(), MODE_STRETCH, resolve(), set() (+10 more)

### Community 73 - "events.rs"
Cohesion: 0.16
Nodes (15): API_EVENT_CUSTOM, ApiEvent, bridge(), poll(), pump(), subscribe(), unsubscribe(), xenus_event_post() (+7 more)

### Community 74 - "cache.c"
Cohesion: 0.19
Nodes (14): cache_now_ms(), find_slot(), mem_available_kb(), xenus_cache_bytes(), xenus_cache_enforce(), xenus_cache_register(), xenus_cache_set(), xenus_cache_tick() (+6 more)

### Community 75 - "audio_android.c"
Cohesion: 0.18
Nodes (11): android_audio_count(), android_audio_get(), android_audio_get_muted(), android_audio_get_volume(), android_audio_probe(), android_audio_set_muted(), android_audio_set_volume(), pulse_alive() (+3 more)

### Community 76 - "bios_backend.c"
Cohesion: 0.28
Nodes (16): copy_str(), detect_audio(), detect_network(), detect_termux(), detect_x11(), detect_xenus(), exec_exists(), file_exists() (+8 more)

### Community 77 - "audio_linux.c"
Cohesion: 0.26
Nodes (13): add_device(), audio_count(), audio_get(), audio_probe(), find_elem(), load_card_names(), map_open_error(), muted_get() (+5 more)

### Community 78 - "ucore/src/wallpaper.rs"
Cohesion: 0.20
Nodes (15): be16(), be32(), le16(), le32(), MODE_CENTER, MODE_FILL, MODE_FIT, MODE_STRETCH (+7 more)

### Community 79 - "xenus-recovery.py"
Cohesion: 0.22
Nodes (10): atomic_write(), load_lib(), main(), make_hash(), password_input(), read_hash(), recover(), safe_file() (+2 more)

### Community 80 - "panel_update"
Cohesion: 0.17
Nodes (17): PanelModuleId, bar_menu_pill(), bar_paint_bg(), format_now(), menubar_h(), find_module(), panel_modules_before(), panel_modules_init() (+9 more)

### Community 81 - "apps.rs"
Cohesion: 0.20
Nodes (18): APP_DIRS, base_name(), launch(), load(), parse_desktop(), refresh(), scan_dir(), snapshot() (+10 more)

### Community 82 - "Atom"
Cohesion: 0.13
Nodes (17): ANY_PROPERTY_TYPE, Atom, BUTTON_PRESS_MASK, change_property32(), change_property8(), EXPOSURE_MASK, KEY_PRESS_MASK, PROPERTY_CHANGE_MASK (+9 more)

### Community 83 - "api/config.c"
Cohesion: 0.24
Nodes (17): clear_table(), default_path(), find_value(), post_config_changed(), trim(), xenus_config_clear(), xenus_config_count(), xenus_config_get() (+9 more)

### Community 84 - "bios.h"
Cohesion: 0.14
Nodes (15): xenus_bios_android_t, xenus_bios_boot_t, xenus_bios_diff_t, xenus_bios_drivers_t, xenus_bios_issue_t, xenus_bios_recovery_t, xenus_bios_system_t, xenus_bios_ucore_t (+7 more)

### Community 85 - "state.rs"
Cohesion: 0.21
Nodes (9): APPS_STATE, AppsState, Core, CORE, Global, PROC_STATE, ProcState, System (+1 more)

### Community 86 - "msgbox_show"
Cohesion: 0.17
Nodes (10): msgbox_button(), msgbox_expose(), msgbox_hide(), msgbox_key(), msgbox_layout(), msgbox_motion(), msgbox_open(), msgbox_show() (+2 more)

### Community 87 - "gpu.c"
Cohesion: 0.25
Nodes (9): ensure_ready(), hal_gpu_capabilities(), hal_gpu_get_info(), hal_gpu_module_init(), hal_gpu_null_backend(), hal_gpu_primary(), null_get(), null_probe() (+1 more)

### Community 88 - "hal_smoke.c"
Cohesion: 0.30
Nodes (13): hal_gpu_available(), build_android_tree(), build_fake_tree(), main(), make_dirs(), pulse_listen(), rm_rf(), test_before_init() (+5 more)

### Community 89 - "capability.c"
Cohesion: 0.21
Nodes (8): deny(), find_subject(), xenus_capability_enforcement(), xenus_security_check(), xenus_security_grant(), xenus_security_has(), xenus_security_revoke(), test_mediated_caps()

### Community 90 - "input.c"
Cohesion: 0.22
Nodes (8): grab_button(), grab_key(), handle_mapping_notify(), input_grab_buttons(), input_grab_client(), input_grab_keys(), input_ungrab_client(), numlock_mask()

### Community 91 - "str_copy"
Cohesion: 0.44
Nodes (10): add_menu_entry(), config_add_defaults_menu(), config_apply_accent(), config_apply_theme(), config_defaults(), config_load(), config_resolve_colors(), set_color_str() (+2 more)

### Community 92 - "xenus.h"
Cohesion: 0.20
Nodes (5): coalescible_event(), draw_win_glyph(), event_next_coalesced(), parse_color(), spawn_xterm_theme()

### Community 93 - "bluetooth_android.c"
Cohesion: 0.33
Nodes (8): android_bt_adapter_count(), android_bt_adapter_get(), android_bt_get_powered(), android_bt_probe(), android_bt_set_discovery(), android_bt_set_powered(), hal_backend_bluetooth_android(), lin()

### Community 94 - "xenus_event"
Cohesion: 0.17
Nodes (12): xenus_event, code, height, id, state, text, time_ms, type (+4 more)

### Community 95 - "cstring"
Cohesion: 0.40
Nodes (11): cstring(), get_bool(), get_int(), get_string(), last_error(), manager(), reset_user(), set_bool() (+3 more)

### Community 96 - "common.c"
Cohesion: 0.36
Nodes (8): xenus_log_level_t, xenus_api_version_check(), xenus_api_version_string(), xenus_log(), xenus_log_level_name(), xenus_strerror(), log_sink(), test_version()

### Community 97 - "stddef"
Cohesion: 0.36
Nodes (4): info_min_size(), set_err(), xenus_loader_open(), xenus_loader_start()

### Community 98 - "bugfix_verify.sh"
Cohesion: 0.33
Nodes (7): bad(), DISPLAY, HOME, ok(), pix(), bugfix_verify.sh script, shot()

### Community 99 - "xenus_plugin_info"
Cohesion: 0.25
Nodes (8): xenus_plugin_info, abi_version, api_major, api_minor, description, info_size, name, version

### Community 100 - "xenus_window_attrs"
Cohesion: 0.25
Nodes (8): xenus_window_attrs, background, height, override_redirect, title, width, x, y

### Community 101 - "install_test.sh"
Cohesion: 0.50
Nodes (6): bad(), do_install(), do_uninstall(), ok(), same_file(), install_test.sh script

### Community 102 - "bios_ui_test.sh"
Cohesion: 0.52
Nodes (5): bad(), HOME, log(), ok(), bios_ui_test.sh script

### Community 103 - "shoot2.sh"
Cohesion: 0.40
Nodes (4): DISPLAY, HOME, shoot2.sh script, shot()

### Community 104 - "shoot.sh"
Cohesion: 0.40
Nodes (3): DISPLAY, HOME, shoot.sh script

## Knowledge Gaps
- **89 isolated node(s):** `background`, `height`, `override_redirect`, `title`, `width` (+84 more)
  These have ≤1 connection - possible missing edges. (Counts symbols only; 486 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **8 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `PATH` connect `desktop/src/util.rs` to `system.rs`, `ucore/src/util.rs`, `fsops.rs`, `session.rs`, `desktop/src/wallpaper.rs`, `types.rs`, `apps.rs`, `cstr_len`, `main.rs`?**
  _High betweenness centrality (0.016) - this node is a cross-community bridge._
- **Are the 68 inferred relationships involving `panel_update()` (e.g. with `fm_close_done()` and `fm_hide()`) actually correct?**
  _`panel_update()` has 68 INFERRED edges - model-reasoned connections that need verification._
- **What connects `background`, `height`, `override_redirect` to the rest of the system?**
  _89 weakly-connected nodes found - possible missing edges._
- **Should `config_manager.c` be split into smaller, more focused modules?**
  _Cohesion score 0.06573957016434892 - nodes in this community are weakly interconnected._
- **Why does `xenus_window_attrs` connect `xenus_window_attrs` to `window.c`?**
  _High betweenness centrality (0.008) - this node is a cross-community bridge._
- **Are the 49 inferred relationships involving `main()` (e.g. with `xenus_app_init()` and `xenus_net_init()`) actually correct?**
  _`main()` has 49 INFERRED edges - model-reasoned connections that need verification._
- **Should `wm.c` be split into smaller, more focused modules?**
  _Cohesion score 0.07802639127940333 - nodes in this community are weakly interconnected._