# Graph Report - xenus  (2026-12-17)

## Corpus Check
- 271 files · ~346,821 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 27 file(s) not represented in the graph (top: (none) 19, .sample 1, .1 1)

## Summary
- 5960 nodes · 17737 edges · 192 communities (178 shown, 14 thin omitted)
- Extraction: 85% EXTRACTED · 15% INFERRED · 0% AMBIGUOUS · INFERRED: 2693 edges (avg confidence: 0.84)
- Token cost: 0 input · 0 output

## Community Hubs (Navigation)
- Rlib Client Core
- X11 Protocol Encoding — EncodeError
- Focus & Keyboard Input — FocusState
- Desktop Window Manager
- UI Widgets & Control Center — fm_draw_ctx()
- Protocol Reply Decoding — ShapeState
- Core Config Manager
- Core Plugin Manager
- App Discovery & Launcher
- Syscalls & Utilities
- App Registry
- Core Runner & Process — Core
- Desktop D-Bus Notifications
- UCore DNS
- Core Auth Failures
- File Manager
- Core Config Channels
- Auth Screen Rendering
- Rlib Resource Manager
- Desktop Config Specs
- UI Widgets & Control Center — config_set_value()
- Settings Panel
- Overlay Window Manager
- Security Cache & Pump
- BIOS Driver
- Core Runner Utilities
- Notification Actions
- Rlib C API Types — xr_event_t
- BIOS Backup & Restore
- Event Queue
- Xlib Event Types — GContext
- Command Menu
- Event Bridging — ApiEvent
- Dock Animations
- HAL Bluetooth
- Installer Manifest
- Rlib Window Specs
- Desktop Icon Layout
- Cache Tests
- Desktop Tray
- Rlib Mock Support
- Security Probe & Limits
- Security Scan Headers
- Security GUI
- Plugin Loader
- Connection IO Actions
- Xauthority Auth
- HAL Linux Backends — bt_adapter_count()
- Panel Bar & Notifications — dock_destroy()
- Session Config & File Utils
- Security Test Helpers
- Config Load & Menu Defaults
- Rlib C API Types — xr_connection
- Rlib Connection Layer — ConnectionError
- Protocol Event Decoding
- Event Bridging — pump()
- Config Channels
- Desktop File Operations
- BIOS Draw & Validation
- Rlib Grab Tests — ambiguous_ungrab_flush_marks_ownership_uncertain_and_release_attempts_both()
- Desktop Clipboard
- Rlib Connection Layer — Connection
- Rlib Server Errors
- Desktop Session Autostart
- Rust Rlib
- Docs — BIOS configuration store (bios.conf)
- Settings Config Schema
- Security Audit Store
- Notification Service
- Rlib Graphics Protocol Tests
- UCore Cache
- Panel Layout
- Core Process Info — StatInfo
- Desktop Settings Snapshot
- Rlib Event ABI
- Protocol Event Parsers
- BIOS Detection
- Plugin ABI
- Core Process Info — SysInfo
- Tools Symbol Scanner
- X11 Setup & Cursors
- Status Indicators
- Security Capability Enforcement
- Rlib ABI Runtime
- Desktop Util Helpers
- DNS & Nameserver API — addr_from_text()
- API Window Slots
- Ref Test Helpers
- Rlib C API Types — CConnection
- Setup Response Parsing
- Clipboard UI — cl_action()
- HAL Backend Selection
- HAL Audio API
- Event Queue Tests — xenus_app_info
- Rlib Benchmarks
- Rlib C API Types — xr_arc_t
- Focus & Keyboard Input — InputError
- Display Connection
- DNS & Nameserver API — add_nameserver()
- Resource Limits
- Xlib Event Types — Display
- Devkit — discover_nameservers
- Graphics Image Math
- Geometry Test Runner
- Geometry ASAN Tests
- Geometry UBSAN Tests
- Rlib Reply Decoder Tests
- Panel Bar & Notifications — find_module()
- Security Audit Ops
- Desktop Dialog
- UI Text Drawing
- HAL Test Utilities
- Desktop Wallpaper
- Desktop X Property Helpers
- Test Harness Helpers
- API Config Table
- Rlib Screen Info ABI
- Protocol Reply Decoding — PacketKind
- HAL Linux Backends — add_device()
- UCore Wallpaper
- Event Queue Tests — svc_notify()
- Android Audio Backend
- Rlib Window Config ABI
- Rlib Graphics Tests
- HAL GPU API
- API Service Registry
- Protocol Visibility Events — CrossingEvent
-  — Bottom Panel / Taskbar
- DNS Test Bench
- Rlib C API Types — xr_extension_info_t
- Security Audit Log
- Rlib Font Info ABI
- Rlib Test Extensions
- Rlib Setup Info
- API Version & Logging — xenus_log_set_sink()
- Rlib Event Decoding Tests
- Core Runner & Process — AppsState
- Android Bluetooth Backend
- Xenus Event Struct
- Rlib Auth Tests
- Rlib Status Codes
- Protocol Notify Detail
- Extension Registry
- API Version & Logging — xenus_api_version_string()
- Clipboard UI — clipboard_count()
- Rlib Grab Tests — big_requests_absent()
-  — Bottom Panel with Tasklist and Status Area
- Install Test Script
- Protocol Configure Events
-  — Clock Widget (16:46 / Oct 03)
-  — XENUS Desktop Screenshot (dark navy wallpaper, black bottom panel)
- Bugfix Verify Script
- Rlib Integration Test — xenus_window_attrs
- Protocol Reader
- Clipboard UI — cl_convert()
- Rlib Arc ABI
- Rlib Integration Test — event_tap()
- X11 Protocol Encoding — GcMask
- Protocol Colormap Events
- Protocol Mapping Events
- Protocol Property Events
- Protocol Visibility Events — VisibilityEvent
- Clipboard UI — cl_handle_request()
- BIOS UI Test Script
- Rlib Shape Extents ABI
- Rlib Server Error ABI
-  — 'Some of Firefox's security features may offer less protection on your current operating system' notice bar
- Screenshot Script
- Rlib Extension Info ABI
- Rlib Rectangle ABI
- Rlib Segment ABI
- Rlib XKB Info ABI
- Protocol Client Message
- Protocol Window Class
- Screenshot Helper
- Docs — Checksummed install manifest
- Rlib Drawable ABI
- Rlib GC Config ABI
- Rlib RGB ABI
- Rlib Cargo Packages
- Clipboard UI — clipboard_window()
- Threat Lab Test
- Devkit — XENUS Context Bundle (src/api/net.c)
- Desktop Cargo Package
- Installer Cargo Package
- UCore Cargo Package
- UCore Global Cell — Global<T>
- UCore Global Cell — Global<T>

## God Nodes (most connected - your core abstractions)
1. `ClientError` - 127 edges
2. `EncodeError` - 108 edges
3. `Client` - 90 edges
4. `panel_update()` - 82 edges
5. `xr_connection` - 75 edges
6. `DecodeError` - 74 edges
7. `decode_event()` - 74 edges
8. `conn()` - 72 edges
9. `Event` - 72 edges
10. `guard()` - 67 edges

## Surprising Connections (you probably didn't know these)
- `HAL standalone hardware abstraction library` --semantically_similar_to--> `UCore hardware honesty`  [INFERRED] [semantically similar]
  README.md → docs/UCORE.md
- `xenus_channels_manager()` --references--> `xenus_config_manager_t`  [EXTRACTED]
  src/config_channels.c → include/xenus/config_manager.h
- `on_event()` --references--> `xenus_event_t`  [EXTRACTED]
  tests/config_channels_test.c → include/xenus/event.h
- `event_tap()` --references--> `xenus_event_t`  [EXTRACTED]
  tests/rlib_capi_test.c → include/xenus/event.h
- `auth_now_ms()` --calls--> `time`  [INFERRED]
  src/auth_screen.c → rust/rlib/include/xenus_rlib.h

## Import Cycles
- 1-file cycle: `rust/rlib/src/connection/transport.rs -> rust/rlib/src/connection/transport.rs`
- 1-file cycle: `rust/ucore/src/util.rs -> rust/ucore/src/util.rs`
- 2-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 2-file cycle: `rust/rlib/src/connection/auth.rs -> rust/rlib/src/connection/mod.rs -> rust/rlib/src/connection/auth.rs`
- 3-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/protocol/reply.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 3-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/protocol/request.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 4-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/connection/mod.rs -> rust/rlib/src/protocol/reply.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 4-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/input.rs -> rust/rlib/src/protocol/reply.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 4-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/connection/mod.rs -> rust/rlib/src/protocol/request.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`

## Hyperedges (group relationships)
- **Single-process poll() loop architecture constraints** — readme_single_poll_loop, docs_ucore_design_contract, docs_cache_trim_policy, docs_runner_direct_exec [INFERRED 0.85]
- **Honesty and fail-closed design principle across subsystems** — readme_fail_closed_launch_gate, docs_bios_honest_boundaries, docs_ucore_hardware_honesty, docs_install_safe_uninstall [INFERRED 0.75]
- **DNS Resolution Flow (resolve → query type → transport → codec)** — devkit_context_bundle_xenus_net_resolve, devkit_context_bundle_dns_query_type, devkit_context_bundle_dns_send_udp, devkit_context_bundle_dns_send_tcp, devkit_context_bundle_xenus_dns_build_query, devkit_context_bundle_xenus_dns_parse_response [EXTRACTED 0.95]
- **Network Initialization and Nameserver Configuration Path** — devkit_context_bundle_xenus_net_api, devkit_context_bundle_xenus_net_init, devkit_context_bundle_xenus_net_config_default, devkit_context_bundle_discover_nameservers, devkit_context_bundle_parse_nameservers_env, devkit_context_bundle_parse_nameservers_file, devkit_context_bundle_xenus_net_get_info [EXTRACTED 0.95]
- **C/Rust DNS Codec ABI Contract and Its Verification** — devkit_context_bundle_net_addr_layout, devkit_context_bundle_dns_wire_codec, devkit_context_bundle_xenus_dns_build_query, devkit_context_bundle_xenus_dns_parse_response, devkit_context_bundle_net_dns_test_equivalence [INFERRED 0.90]
- **Composited Desktop Chrome (window, menu, panel)** — screenshot_desktop_titlebar, screenshot_desktop_start_menu, screenshot_desktop_bottom_panel, screenshot_desktop_blue_accent_palette [INFERRED 0.85]
- **Panel Status Cluster (launcher, task, indicators, clock)** — screenshot_desktop_launcher_icon, screenshot_desktop_task_button, screenshot_desktop_status_indicators, screenshot_desktop_clock_widget [EXTRACTED 1.00]
- **Runtime evidence of a working XENUS session with third-party X11 client (Firefox)** — screenshot_firefox_firefox_window, screenshot_firefox_xenus_taskbar, screenshot_firefox_window_decoration_theme [INFERRED 0.85]
- **Taskbar status cluster (tray, clock, launcher, window button)** — screenshot_menu_taskbar, screenshot_menu_system_tray, screenshot_menu_clock_widget, screenshot_menu_editor_window [EXTRACTED 1.00]
- **Flat dark chrome style shared by menu, titlebar and taskbar** — screenshot_menu_dark_flat_design_identity, screenshot_menu_start_menu, screenshot_menu_window_titlebar, screenshot_menu_taskbar [INFERRED 0.75]
- **Desktop UI composition in screenshot** — screenshot_missing_xenus_desktop, screenshot_missing_bottom_panel, screenshot_missing_no_terminal_found_dialog, screenshot_missing_dark_navy_black_gold_theme [EXTRACTED 1.00]
- **Panel widget set** — screenshot_missing_bottom_panel, screenshot_missing_tray_status_indicators, screenshot_missing_workspace_grid_launcher [EXTRACTED 1.00]
- **Terminal launcher resolution failure and remediation** — screenshot_missing_no_terminal_found_dialog, screenshot_missing_terminal_env_fallback, screenshot_missing_xterm_terminal_dependency [EXTRACTED 1.00]
- **Shell Chrome Rendering Surface (WM decorations + tasklist + status + launcher)** — screenshot_window_manager_decorations, screenshot_bottom_panel_tasklist, screenshot_clock_status_widget, screenshot_launcher_grid_button [INFERRED 0.85]
- **Text Integrity Defects in Shell-Supplied Strings** — screenshot_mojibake_title_artifacts, screenshot_clock_status_widget, screenshot_window_manager_decorations [INFERRED 0.65]
- **LSBFirst little-endian wire encoding pipeline** — rust_rlib_protocol_lsbfirst, rust_rlib_protocol_big_requests, rust_rlib_protocol_dmax, rust_rlib_protocol_connection, rust_rlib_abi_input_validation [INFERRED 0.85]
- **C ABI safety boundary model** — rust_rlib_abi_safe_core_crate, rust_rlib_abi_capi_crate, rust_rlib_abi_panic_containment, rust_rlib_abi_no_internal_types_rule, rust_rlib_abi_opaque_handle_model, rust_rlib_abi_xr_event_t [INFERRED 0.85]
- **Client / resource / event stack (Stage 3)** — rust_rlib_protocol_client, rust_rlib_protocol_resource_manager, rust_rlib_protocol_event_queue, rust_rlib_protocol_properties, rust_rlib_protocol_deferred_packet_retention [INFERRED 0.85]

## Communities (192 total, 14 thin omitted)

### Community 0 - "Rlib Client Core"
Cohesion: 0.05
Nodes (31): check_sequence(), Client, ClientError, Connection, Decode, Display, Encode, EventQueue (+23 more)

### Community 1 - "X11 Protocol Encoding — EncodeError"
Cohesion: 0.06
Nodes (134): EncodeError, BigRequestsRequired, FieldTooLong, InvalidDataLength, InvalidFormat, InvalidValue, LengthOverflow, UnalignedRequest (+126 more)

### Community 2 - "Focus & Keyboard Input — FocusState"
Cohesion: 0.02
Nodes (80): BUTTON1_MASK, BUTTON2_MASK, BUTTON3_MASK, BUTTON4_MASK, BUTTON5_MASK, BUTTON_1_MASK, BUTTON_1_MOTION_MASK, BUTTON_2_MASK (+72 more)

### Community 3 - "Desktop Window Manager"
Cohesion: 0.05
Nodes (102): desk_drag(), desktop_expose(), dock_raise(), grab_button(), grab_key(), handle_button_press(), handle_mapping_notify(), input_grab_buttons() (+94 more)

### Community 4 - "UI Widgets & Control Center — fm_draw_ctx()"
Cohesion: 0.06
Nodes (94): fm_draw_ctx(), fm_draw_search(), ov_paint(), sg_card(), sg_paint_btn(), sd_draw(), st_icon(), content_w() (+86 more)

### Community 5 - "Protocol Reply Decoding — ShapeState"
Cohesion: 0.05
Nodes (99): ShapeState, MAX_ATOM_CACHE_ENTRIES, PROPERTY_CHUNK_WORDS, DecodeError, InvalidLength, InvalidPacketType, InvalidValue, LengthOverflow (+91 more)

### Community 6 - "Core Config Manager"
Cohesion: 0.07
Nodes (93): ascii_ieq(), bytes_of(), cbytes(), CfgEntry, CfgManager, CfgSpec, channel_key(), CHANNEL_LEN (+85 more)

### Community 7 - "Core Plugin Manager"
Cohesion: 0.05
Nodes (80): ABI_VERSION, access(), AUDIT_CAPABILITY_DENIED, AUDIT_CAPABILITY_GRANTED, CAP_PLUGIN_DEFAULT, copy_cstr(), DESC_LEN, dlclose() (+72 more)

### Community 8 - "App Discovery & Launcher"
Cohesion: 0.05
Nodes (100): APP_DIRS, autostart(), base_name(), BROWSERS, cmp_ci(), contains_ci(), correlate(), detect() (+92 more)

### Community 9 - "Syscalls & Utilities"
Cohesion: 0.05
Nodes (70): is_critical(), access(), access_ok(), Buf<N>, c_array_to_vec(), clock_gettime(), CLOCK_MONOTONIC, close() (+62 more)

### Community 10 - "App Registry"
Cohesion: 0.06
Nodes (57): apps_browser(), apps_editor(), apps_file_kind(), apps_filemanager(), apps_free(), apps_have(), apps_imageviewer(), apps_mediaplayer() (+49 more)

### Community 11 - "Core Runner & Process — Core"
Cohesion: 0.03
Nodes (71): xenus_core_load(), xenus_core_log_entries(), xenus_core_modules(), xenus_core_services(), add_service(), services(), entries(), snapshot() (+63 more)

### Community 12 - "Desktop D-Bus Notifications"
Cohesion: 0.06
Nodes (52): authenticate(), available(), build_message(), BUS_NAME, BUS_PATH, call_blocking(), connect_bus(), emit_signal() (+44 more)

### Community 13 - "UCore DNS"
Cohesion: 0.06
Nodes (59): ApiBus, ApiEvent, ApiEventFn, ApiSub, bus(), BUS, ERR_ARG, ERR_FULL (+51 more)

### Community 14 - "Core Auth Failures"
Cohesion: 0.09
Nodes (63): auth_clear_failures(), auth_ct_equal(), auth_fail_path(), auth_generate_recovery_key(), auth_hash_valid(), auth_load_failures(), auth_now_ms(), auth_password_ok() (+55 more)

### Community 15 - "File Manager"
Cohesion: 0.09
Nodes (62): fm_button(), fm_cache_sync(), fm_cd(), fm_cd_parent(), fm_clipboard_set(), fm_close_done(), fm_collect(), fm_ctx_activate() (+54 more)

### Community 16 - "Core Config Channels"
Cohesion: 0.12
Nodes (67): xenus_cfg_entry_t, xenus_cfg_source_t, xenus_cfg_spec_t, xenus_cfg_type_t, xenus_config_manager_t, ascii_alpha(), ascii_digit(), ascii_ieq() (+59 more)

### Community 17 - "Auth Screen Rendering"
Cohesion: 0.09
Nodes (59): auth_caret_on(), auth_layout(), auth_now_ms(), auth_screen_close(), auth_screen_draw(), auth_screen_handle_event(), auth_screen_open(), auth_screen_tick() (+51 more)

### Community 18 - "Rlib Resource Manager"
Cohesion: 0.05
Nodes (23): Font, GC_VALUE_MASK_ALLOWED, GetImageResult, Image, raw_enum!, Pixmap, Segment, LiveResource (+15 more)

### Community 19 - "Desktop Config Specs"
Cohesion: 0.09
Nodes (58): bind(), boolean(), build_specs(), CfgSpec, channels(), choice(), cstring(), DISPLAY_SPECS (+50 more)

### Community 20 - "UI Widgets & Control Center — config_set_value()"
Cohesion: 0.08
Nodes (50): config_set_value(), cc_action(), cc_apply_accent(), cc_apply_theme(), cc_bold(), cc_draw(), cc_hit(), cc_hit_at() (+42 more)

### Community 21 - "Settings Panel"
Cohesion: 0.11
Nodes (53): settings_button(), settings_close(), settings_expose(), settings_key(), settings_motion(), settings_redraw(), settings_toggle(), st_about() (+45 more)

### Community 22 - "Overlay Window Manager"
Cohesion: 0.07
Nodes (54): clipboard_cleanup(), control_center_cleanup(), desktop_cleanup(), fm_cleanup(), fm_hide(), cleanup(), motion_shutdown(), notification_center_cleanup() (+46 more)

### Community 23 - "Security Cache & Pump"
Cohesion: 0.07
Nodes (53): xenus_scan_result_t, xenus_policy_get(), acc_add(), cache_clear(), cache_drop(), cache_lookup(), cache_pressure_release(), cache_store() (+45 more)

### Community 24 - "BIOS Driver"
Cohesion: 0.09
Nodes (52): xenus_bios_engine_touch(), activate_row(), adjust_boot(), alloc_color(), android_available(), android_desc(), android_flag(), android_label() (+44 more)

### Community 25 - "Core Runner Utilities"
Cohesion: 0.09
Nodes (55): access(), close(), dup2(), EINTR, ERR_ARG, ERR_EMPTY, ERR_EXEC, ERR_FORK (+47 more)

### Community 26 - "Notification Actions"
Cohesion: 0.08
Nodes (43): xenus_notify_total(), control_center_hide(), control_center_key(), control_center_open(), control_center_toggle(), control_center_window(), fm_open(), fm_window() (+35 more)

### Community 27 - "Rlib C API Types — xr_event_t"
Cohesion: 0.05
Nodes (35): client_err(), copy_common(), guard_int(), guard_ptr(), map_client_error(), map_mapping_request(), next_queued_event(), set_error() (+27 more)

### Community 28 - "BIOS Backup & Restore"
Cohesion: 0.11
Nodes (53): xenus_bios_config_t, xenus_bios_diff_t, xenus_bios_engine_t, xenus_bios_validation_t, add_issue(), backup_name_match(), config_home(), copy_file() (+45 more)

### Community 29 - "Event Queue"
Cohesion: 0.06
Nodes (21): EVENT_TYPE_EXPOSE, EVENT_TYPE_MOTION_NOTIFY, EventQueue, EventQueueConfig, EventQueueError, Decode, InvalidConfig, QueueFull (+13 more)

### Community 30 - "Xlib Event Types — GContext"
Cohesion: 0.10
Nodes (49): draw(), BUTTON1_MASK, BUTTON_PRESS, CLIENT_MESSAGE, CONFIGURE_NOTIFY, CONTROL_MASK, CURRENT_TIME, DESTROY_NOTIFY (+41 more)

### Community 31 - "Command Menu"
Cohesion: 0.10
Nodes (46): app_icon_kind(), cmd_draw(), cmd_expose(), cmd_hide(), cmd_key(), cmd_run_line(), cmd_show(), cmd_submit() (+38 more)

### Community 32 - "Event Bridging — ApiEvent"
Cohesion: 0.10
Nodes (33): API_EVENT_CUSTOM, ApiEvent, bridge(), emit(), log_dnd(), poll(), subscribe(), unsubscribe() (+25 more)

### Community 33 - "Dock Animations"
Cohesion: 0.10
Nodes (39): app_initial(), dock_anim_target(), dock_anim_to(), dock_animations_changed(), dock_app_anchor(), dock_button_press(), dock_client_anchor(), dock_close_hit() (+31 more)

### Community 34 - "HAL Bluetooth"
Cohesion: 0.11
Nodes (37): hal_audio_backend_name(), ensure_ready(), hal_bluetooth_adapter_count(), hal_bluetooth_available(), hal_bluetooth_backend_name(), hal_bluetooth_capabilities(), hal_bluetooth_get_adapter(), hal_bluetooth_get_powered() (+29 more)

### Community 35 - "Installer Manifest"
Cohesion: 0.14
Nodes (38): absolute(), build_items(), checked_destination(), cmd_install(), cmd_repair(), cmd_status(), cmd_uninstall(), cmd_verify() (+30 more)

### Community 36 - "Rlib Window Specs"
Cohesion: 0.09
Nodes (32): main(), proc_cpu_ticks(), proc_status_kb(), CreateWindowSpec, WindowAttributes, WindowConfig, atom_name_reply(), atoms_property_formats_large_property_chunks_and_delete_use_exact_wire() (+24 more)

### Community 37 - "Desktop Icon Layout"
Cohesion: 0.11
Nodes (40): bottom_limit(), cell_taken(), clamp_pos(), desk_clear(), desk_clear_all(), desk_draw_glyph(), desk_draw_label(), desk_hit() (+32 more)

### Community 38 - "Cache Tests"
Cohesion: 0.08
Nodes (29): cache_now_ms(), find_slot(), mem_available_kb(), xenus_cache_bytes(), xenus_cache_enforce(), xenus_cache_register(), xenus_cache_set(), xenus_cache_tick() (+21 more)

### Community 39 - "Desktop Tray"
Cohesion: 0.10
Nodes (37): cleanup(), count(), dock(), dpy_ptr(), handle_event(), is_available(), layout(), MAX_ICONS (+29 more)

### Community 40 - "Rlib Mock Support"
Cohesion: 0.12
Nodes (32): wait_for_reply_preserves_events_and_protocol_errors_order(), connects_via_linux_abstract_socket(), focus_request(), handles_partial_server_writes_and_preserves_out_of_order_replies(), negotiates_big_requests_and_enforces_negotiated_dmax(), options(), preserves_events_and_errors_while_waiting_for_reply(), queue_overflow_preserves_deferred_packet_and_recovers() (+24 more)

### Community 41 - "Security Probe & Limits"
Cohesion: 0.08
Nodes (32): xenus_notification, body, id, time_ms, title, xenus_sandbox_tier_t, apply_rlimits(), copy_file() (+24 more)

### Community 42 - "Security Scan Headers"
Cohesion: 0.05
Nodes (42): xenus_audit_entry, detail, event, risk, subject, xenus_audit_entry_t, time_ms, xenus_audit_event_t (+34 more)

### Community 43 - "Security GUI"
Cohesion: 0.09
Nodes (37): xenus_scan_mode_t, auth_screen_active(), dock_tick(), event_loop(), notification_service_fd(), notification_service_ready(), panel_timeout_ms(), xenus_security_pending() (+29 more)

### Community 44 - "Plugin Loader"
Cohesion: 0.11
Nodes (34): xenus_plugin_info_t, xenus_api_version_check(), info_min_size(), set_err(), xenus_loader_close(), xenus_loader_open(), xenus_loader_start(), xenus_loader_stop() (+26 more)

### Community 45 - "Connection IO Actions"
Cohesion: 0.07
Nodes (21): BufferedIo<S>, handles_partial_reads_timeouts_and_eof_without_losing_bytes(), preserves_output_across_partial_writes_and_timeouts(), ReadAction, Data, Eof, Interrupted, WouldBlock (+13 more)

### Community 46 - "Xauthority Auth"
Cohesion: 0.09
Nodes (23): AUTH_NAME, AuthCookie, AuthEntry, AuthError, DuplicateName, FileTooLarge, Io, Malformed (+15 more)

### Community 47 - "HAL Linux Backends — bt_adapter_count()"
Cohesion: 0.11
Nodes (26): bt_adapter_get(), bt_get_powered(), bt_probe(), bt_set_discovery(), bt_set_powered(), map_open_error(), resolve_rfkill_indexes(), rf_find() (+18 more)

### Community 48 - "Panel Bar & Notifications — dock_destroy()"
Cohesion: 0.10
Nodes (29): dock_destroy(), menu_is_open(), bar_menu_pill(), bar_open_menu(), bar_paint_bg(), display_app_name(), format_now(), menubar_h() (+21 more)

### Community 49 - "Session Config & File Utils"
Cohesion: 0.08
Nodes (30): xenus_channels_get_bool(), client_supports_delete(), collect_dir(), command_basename(), command_matches(), ensure_parent(), list_has(), read_autostart() (+22 more)

### Community 50 - "Security Test Helpers"
Cohesion: 0.10
Nodes (30): xenus_bait_kind_t, xenus_service_call_as(), deny(), find_subject(), xenus_capability_enforcement(), xenus_security_check(), xenus_security_grant(), xenus_security_has() (+22 more)

### Community 51 - "Config Load & Menu Defaults"
Cohesion: 0.11
Nodes (29): dock_anim_step(), clamp01(), motion_cancel_owner(), motion_ease(), motion_ease_in(), motion_ease_in_back(), motion_ease_in_out(), motion_ease_out() (+21 more)

### Community 52 - "Rlib C API Types — xr_connection"
Cohesion: 0.21
Nodes (38): conn(), guard(), shape_kind(), xr_alloc_color(), xr_change_property(), xr_change_property_u32(), xr_clear_area(), xr_connection (+30 more)

### Community 53 - "Rlib Connection Layer — ConnectionError"
Cohesion: 0.08
Nodes (27): build_setup_request(), connect_unix_stream(), ConnectionError, Auth, Closed, Connect, Decode, Display (+19 more)

### Community 54 - "Protocol Event Decoding"
Cohesion: 0.10
Nodes (38): decode_event(), decode_generic(), Event, ButtonPress, ButtonRelease, CirculateNotify, CirculateRequest, ClientMessage (+30 more)

### Community 55 - "Event Bridging — pump()"
Cohesion: 0.07
Nodes (34): pump(), bytes(), xenus_apps_autostart(), xenus_apps_file_kind(), xenus_apps_have(), xenus_apps_is_gui(), xenus_apps_menu_build(), xenus_apps_pick() (+26 more)

### Community 56 - "Config Channels"
Cohesion: 0.12
Nodes (36): define_channels(), xenus_channels_error(), xenus_channels_get(), xenus_channels_get_int(), xenus_channels_get_string(), xenus_channels_init(), xenus_channels_load(), xenus_channels_manager() (+28 more)

### Community 57 - "Desktop File Operations"
Cohesion: 0.15
Nodes (32): cancelled(), clear_error(), copy(), copy_file(), copy_tree(), delete(), devices(), errno_code() (+24 more)

### Community 58 - "BIOS Draw & Validation"
Cohesion: 0.28
Nodes (37): collect_validation(), content_top(), content_w(), content_x(), copy_str(), draw_all(), draw_android(), draw_boot() (+29 more)

### Community 59 - "Rlib Grab Tests — ambiguous_ungrab_flush_marks_ownership_uncertain_and_release_attempts_both()"
Cohesion: 0.18
Nodes (35): ambiguous_ungrab_flush_marks_ownership_uncertain_and_release_attempts_both(), change_keyboard_mapping_encodes_exactly_and_rejects_bad_counts(), connect(), focus_event(), focus_reply(), grab_closed_connection_marks_ownership_uncertain(), grab_known_server_failure_preserves_existing_ownership(), grab_reply() (+27 more)

### Community 60 - "Desktop Clipboard"
Cohesion: 0.12
Nodes (29): cleanup(), CLIP, ClipboardState, copy_paste_error(), get(), handle_clear(), handle_event(), handle_notify() (+21 more)

### Community 61 - "Rlib Connection Layer — Connection"
Cohesion: 0.12
Nodes (9): map_server_error(), _map_server_error(), Connection, Server, DeferredPacket, Error, Event, Reply (+1 more)

### Community 62 - "Rlib Server Errors"
Cohesion: 0.06
Nodes (25): Error, Decode, Encode, ServerErrorCode, BadAccess, BadAlloc, BadAtom, BadColormap (+17 more)

### Community 63 - "Desktop Session Autostart"
Cohesion: 0.12
Nodes (31): AutostartEntry, clear(), collect_autostart(), desktop_matches(), grant_consent(), load(), MAX_APPS, parse_autostart() (+23 more)

### Community 64 - "Rust Rlib"
Cohesion: 0.07
Nodes (31): capi crate (rust/rlib/capi, only unsafe FFI crate), Error reporting: xr_last_error thread-local, xr_take_error async queue, Request/reply validation before encode or accept, Connection-local opaque generational resource handles, Ownership and lifetime table (connection, window, gc, pixmap, font), Safe rlib core crate (rust/rlib/src, forbid(unsafe_code)), libxenus_rlib_capi.a staticlib build integration, XENUS Rlib C ABI (Stage 7) (+23 more)

### Community 65 - "Docs — BIOS configuration store (bios.conf)"
Cohesion: 0.08
Nodes (29): BIOS configuration store (bios.conf), BIOS recovery and backups, XENUS BIOS (X-FIRM), xfirm launcher, Bounded 8-slot cache registry with release callbacks, XENUS bounded cache engine, Cache Rust/C equivalence testing, Direct fork+execv execution (+21 more)

### Community 66 - "Settings Config Schema"
Cohesion: 0.14
Nodes (32): copy_line(), ensure_parent(), line_key(), xenus_cfg_save_user_merge(), xenus_cfg_set_bool(), desk_set_wallpaper(), apply_cfg(), define_schema() (+24 more)

### Community 67 - "Security Audit Store"
Cohesion: 0.13
Nodes (28): alloc_entry(), audit_with_meta(), dummy_for(), ensure_dir(), find_by_path(), leaf_ok(), mode_for(), proc_comm() (+20 more)

### Community 68 - "Notification Service"
Cohesion: 0.12
Nodes (17): xenus_notify_count(), notification_service_status(), notification_service_stop(), notification_service_tick(), ns_default_timeout_ms(), ns_filter(), ns_find(), ns_handle_capabilities() (+9 more)

### Community 69 - "Rlib Graphics Protocol Tests"
Cohesion: 0.12
Nodes (19): Arc, clear_and_copy_requests_match_exact_wire_layout(), color_requests_match_exact_wire_layout(), drawing_requests_match_exact_wire_layout(), font_and_text_requests_match_exact_wire_layout(), gc_requests_match_exact_wire_layout_and_validate_inputs(), pixmap_and_image_requests_match_exact_wire_layout(), shape_requests_match_exact_wire_layout() (+11 more)

### Community 70 - "UCore Cache"
Cohesion: 0.16
Nodes (27): BUDGET_BYTES, Cache, cache(), CACHE, CHECK_MS, EMPTY_SLOT, enforce(), find() (+19 more)

### Community 71 - "Panel Layout"
Cohesion: 0.15
Nodes (26): clock_text(), Layout, layout(), LAYOUT, localtime_r(), module_visible(), MODULES, MONTHS (+18 more)

### Community 72 - "Core Process Info — StatInfo"
Cohesion: 0.13
Nodes (31): xenus_core_process_action(), xenus_core_process_get(), xenus_core_process_launched(), xenus_core_processes(), mod_process_init(), action(), action_name(), get() (+23 more)

### Community 73 - "Desktop Settings Snapshot"
Cohesion: 0.16
Nodes (24): blank_snapshot(), collect(), copy_c(), Hardware, NAME_LEN, refresh(), SettingsSnapshot, snapshot() (+16 more)

### Community 74 - "Rlib Event ABI"
Cohesion: 0.06
Nodes (31): xr_event, atom, border_width, button, count, data, data_len, detail (+23 more)

### Community 75 - "Protocol Event Parsers"
Cohesion: 0.08
Nodes (29): ButtonEvent, CirculateNotifyEvent, CirculatePlace, Bottom, Top, Unknown, CirculateRequestEvent, ConfigureNotifyEvent (+21 more)

### Community 76 - "BIOS Detection"
Cohesion: 0.17
Nodes (23): copy_str(), detect_audio(), detect_network(), detect_termux(), detect_x11(), detect_xenus(), exec_exists(), file_exists() (+15 more)

### Community 77 - "Plugin ABI"
Cohesion: 0.09
Nodes (23): xenus_api_t, xenus_plugin_info, abi_version, api_major, api_minor, description, xenus_plugin_info_fn, info_size (+15 more)

### Community 78 - "Core Process Info — SysInfo"
Cohesion: 0.14
Nodes (28): xenus_core_started_ms(), xenus_core_sysinfo(), xenus_core_uptime(), config_path_ptr(), count_proc_entries(), cpu_idle_ticks(), cpu_total_ticks(), detect_platform() (+20 more)

### Community 79 - "Tools Symbol Scanner"
Cohesion: 0.14
Nodes (14): git_files(), main(), read(), symbols(), atomic_write(), load_lib(), main(), make_hash() (+6 more)

### Community 80 - "X11 Setup & Cursors"
Cohesion: 0.08
Nodes (22): xenus_core_app_t, xenus_core_event_cb, xenus_core_event_t, xenus_core_hardware_t, xenus_core_launch_t, xenus_core_load_t, xenus_core_log_entry_t, xenus_core_meminfo_t (+14 more)

### Community 81 - "Status Indicators"
Cohesion: 0.15
Nodes (19): hal_parse_u64_hex(), hal_read_text_file(), iface_find(), now_ms(), read_file(), refresh(), scan_interfaces(), scan_power() (+11 more)

### Community 82 - "Security Capability Enforcement"
Cohesion: 0.15
Nodes (26): xenus_decision_t, xenus_security_features_t, copy_resolved(), first_word(), resolve_default_dir(), resolve_target(), trust_slot(), xenus__ensure() (+18 more)

### Community 83 - "Rlib ABI Runtime"
Cohesion: 0.07
Nodes (27): xr_arc_t, xr_connection, xr_drawable_t, xr_event_t, xr_extension_info_t, xr_font_info_t, xr_font_t, xr_gc_config_t (+19 more)

### Community 84 - "Desktop Util Helpers"
Cohesion: 0.10
Nodes (16): autostart_dirs(), bytes_to_string(), config_home(), cstr_len(), data_home(), ensure_parent(), home(), PATH_MAX (+8 more)

### Community 85 - "DNS & Nameserver API — addr_from_text()"
Cohesion: 0.23
Nodes (25): xenus_net_addr_t, addr_from_text(), dns_next_id(), dns_query_type(), dns_send_tcp(), dns_send_udp(), make_socket(), now_ms() (+17 more)

### Community 86 - "API Window Slots"
Cohesion: 0.23
Nodes (23): xenus_window, xenus_window_attrs_t, xenus_window_t, check_win(), drain_async_errors(), find_slot(), log_rlib_error(), translate() (+15 more)

### Community 87 - "Ref Test Helpers"
Cohesion: 0.16
Nodes (21): check(), cmp_menu(), main(), make_exe(), now_ns(), peak_kb(), ref_clean_exec(), ref_copy() (+13 more)

### Community 88 - "Rlib C API Types — CConnection"
Cohesion: 0.12
Nodes (22): CConnection, char_width(), copy_to_caller(), FfiResult, gc_values_from_config(), parse_enum(), query_font_cached(), read_out() (+14 more)

### Community 89 - "Setup Response Parsing"
Cohesion: 0.17
Nodes (14): parse_setup_response(), parse_success(), SetupError, AuthenticationRequired, ByteOrderMismatch, InvalidPacket, Rejected, SetupReader<'a> (+6 more)

### Community 90 - "Clipboard UI — cl_action()"
Cohesion: 0.16
Nodes (19): cl_action(), cl_age(), cl_draw(), cl_flatten(), cl_hit(), cl_hit_at(), cl_line(), cl_muted() (+11 more)

### Community 91 - "HAL Backend Selection"
Cohesion: 0.11
Nodes (13): hal_is_android(), hal_backend_audio_android(), android_gpu_count(), android_gpu_get(), android_gpu_probe(), fill_node_info(), hal_backend_gpu_android(), open_gpu_node() (+5 more)

### Community 92 - "HAL Audio API"
Cohesion: 0.18
Nodes (20): ensure_ready(), hal_audio_available(), hal_audio_capabilities(), hal_audio_device_count(), hal_audio_get_device(), hal_audio_get_master_volume(), hal_audio_get_muted(), hal_audio_module_init() (+12 more)

### Community 93 - "Event Queue Tests — xenus_app_info"
Cohesion: 0.11
Nodes (20): xenus_api, version_major, version_minor, xenus_app_info, author, description, name, version (+12 more)

### Community 94 - "Rlib Benchmarks"
Cohesion: 0.18
Nodes (9): draw_batch(), elapsed_us(), event_batch(), main(), now_ns(), open_close(), property_batch(), sync_roundtrip() (+1 more)

### Community 95 - "Rlib C API Types — xr_arc_t"
Cohesion: 0.29
Nodes (23): arg_err(), convert_arcs(), raw_slice(), xr_arc_t, xr_copy_area(), xr_copy_plane(), xr_draw_line(), xr_drawable_t (+15 more)

### Community 96 - "Focus & Keyboard Input — InputError"
Cohesion: 0.12
Nodes (8): InputError, InvalidFocusTarget, InvalidMapping, KeycodeOutOfRange, MappingReplyMismatch, KeyboardMapping, Keycode, Keysym

### Community 97 - "Display Connection"
Cohesion: 0.12
Nodes (9): Display, DisplayError, InvalidSyntax, MissingEnvironment, NotUnicode, OutOfRange, Unsupported, parse_decimal_u16() (+1 more)

### Community 98 - "DNS & Nameserver API — add_nameserver()"
Cohesion: 0.18
Nodes (22): xenus_net_config_t, add_nameserver(), discover_nameservers(), parse_nameservers_env(), parse_nameservers_file(), xenus_net_close(), xenus_net_config(), xenus_net_config_default() (+14 more)

### Community 99 - "Resource Limits"
Cohesion: 0.14
Nodes (19): xenus_resource_limits, cpu_seconds, fsize_bytes, nofile, nproc, ram_bytes, xenus_resource_limits_t, wall_seconds (+11 more)

### Community 100 - "Xlib Event Types — Display"
Cohesion: 0.23
Nodes (23): init(), open(), init(), change_property32(), change_property8(), Display, intern(), Window (+15 more)

### Community 101 - "Devkit — discover_nameservers"
Cohesion: 0.15
Nodes (22): discover_nameservers, dns_next_id Entropy Source, dns_query_type, dns_send_tcp, dns_send_udp, DNS Truncation (TC bit) TCP Retry, Rust DNS Wire-Format Codec, Single poll() Event Loop (src/main.c) (+14 more)

### Community 102 - "Graphics Image Math"
Cohesion: 0.10
Nodes (20): Graphics, Resource, round_up_bits(), scanline_pad(), xy_image_len(), z_image_len(), GraphicsError, EmptyList (+12 more)

### Community 103 - "Geometry Test Runner"
Cohesion: 0.20
Nodes (22): active(), bad(), chan(), check(), cleanup(), DISPLAY, dock_icon(), dock_win() (+14 more)

### Community 104 - "Geometry ASAN Tests"
Cohesion: 0.19
Nodes (21): active(), bad(), chan(), check(), DISPLAY, dock_icon(), dock_win(), geom_h() (+13 more)

### Community 105 - "Geometry UBSAN Tests"
Cohesion: 0.19
Nodes (21): active(), bad(), chan(), check(), DISPLAY, dock_icon(), dock_win(), geom_h() (+13 more)

### Community 106 - "Rlib Reply Decoder Tests"
Cohesion: 0.19
Nodes (14): all_stage5_reply_decoders_reject_every_truncation(), color_replies_decode_and_validate_lengths(), get_image_reply_decodes_depth_visual_and_payload(), i16le(), query_colors_reply_decodes_exact_length_and_overflow_cases(), query_font_reply_decodes_and_validates_structure(), reply(), sample_font_reply() (+6 more)

### Community 107 - "Panel Bar & Notifications — find_module()"
Cohesion: 0.13
Nodes (12): PanelModuleId, find_module(), panel_modules_before(), panel_modules_init(), panel_modules_name(), panel_modules_order(), panel_modules_reload(), panel_modules_shutdown() (+4 more)

### Community 108 - "Security Audit Ops"
Cohesion: 0.16
Nodes (18): xenus_mirage_kind_t, sg_toggle_mirage(), audit_with_meta(), find_entry(), is_escape_op(), is_modify_op(), name_ok(), proc_comm() (+10 more)

### Community 109 - "Desktop Dialog"
Cohesion: 0.20
Nodes (16): activate(), Button, button_labels(), cleanup(), close(), DIALOG, DialogState, DIM (+8 more)

### Community 110 - "UI Text Drawing"
Cohesion: 0.13
Nodes (11): draw_text(), draw_text_bold(), draw_text_clip(), draw_text_small(), focus_drop(), focus_track(), selfdrag_window(), ui_draw_traffic() (+3 more)

### Community 111 - "HAL Test Utilities"
Cohesion: 0.19
Nodes (11): gpu_type_str(), build_android_tree(), build_fake_tree(), main(), make_dirs(), pulse_listen(), rm_rf(), test_status_strings() (+3 more)

### Community 112 - "Desktop Wallpaper"
Cohesion: 0.20
Nodes (18): MODE_CENTER, MODE_FILL, MODE_FIT, mode_index(), mode_name(), MODE_STRETCH, resolve(), set() (+10 more)

### Community 113 - "Desktop X Property Helpers"
Cohesion: 0.12
Nodes (20): ANY_PROPERTY_TYPE, Atom, BUTTON_PRESS_MASK, EXPOSURE_MASK, KEY_PRESS_MASK, PROPERTY_CHANGE_MASK, read_property(), send_client_message() (+12 more)

### Community 114 - "Test Harness Helpers"
Cohesion: 0.15
Nodes (15): xenus_bios_android_t, xenus_bios_boot_t, xenus_bios_drivers_t, xenus_bios_issue_t, xenus_bios_recovery_t, xenus_bios_system_t, xenus_bios_ucore_t, command_exists() (+7 more)

### Community 115 - "API Config Table"
Cohesion: 0.21
Nodes (18): svc_config_get(), clear_table(), default_path(), find_value(), post_config_changed(), trim(), xenus_config_clear(), xenus_config_count() (+10 more)

### Community 116 - "Rlib Screen Info ABI"
Cohesion: 0.10
Nodes (20): xr_screen_info, bitmap_bit_order, black_pixel, colormap, height, height_mm, image_byte_order, max_keycode (+12 more)

### Community 117 - "Protocol Reply Decoding — PacketKind"
Cohesion: 0.22
Nodes (16): PacketKind, Error, Event, Reply, Request, big_requests_enable_reply_decodes_dmax_and_validates(), geometry_and_query_tree_replies_decode(), get_property_reply_decodes_formats_and_validates_lengths() (+8 more)

### Community 118 - "HAL Linux Backends — add_device()"
Cohesion: 0.26
Nodes (13): add_device(), audio_count(), audio_get(), audio_probe(), find_elem(), load_card_names(), map_open_error(), muted_get() (+5 more)

### Community 119 - "UCore Wallpaper"
Cohesion: 0.20
Nodes (15): be16(), be32(), le16(), le32(), MODE_CENTER, MODE_FILL, MODE_FIT, MODE_STRETCH (+7 more)

### Community 120 - "Event Queue Tests — svc_notify()"
Cohesion: 0.20
Nodes (16): xenus_event_fn, xenus_notification_t, svc_notify(), xenus_event_clear(), xenus_event_dispatch(), xenus_event_now_ms(), xenus_event_pending(), xenus_event_post() (+8 more)

### Community 121 - "Android Audio Backend"
Cohesion: 0.21
Nodes (11): android_audio_count(), android_audio_get(), android_audio_get_muted(), android_audio_get_volume(), android_audio_probe(), android_audio_set_muted(), android_audio_set_volume(), pulse_alive() (+3 more)

### Community 122 - "Rlib Window Config ABI"
Cohesion: 0.12
Nodes (17): xr_window_config, background_pixel, border_width, class_hint, depth, event_mask, has_background, has_event_mask (+9 more)

### Community 123 - "Rlib Graphics Tests"
Cohesion: 0.38
Nodes (15): connect(), get_image_reply(), graphics_lifecycle_and_typed_client_operations(), graphics_server_errors_sequence_errors_and_malformed_replies_surface(), i16le(), image_and_argument_validation_rejects_before_transmission(), next_request(), options() (+7 more)

### Community 124 - "HAL GPU API"
Cohesion: 0.22
Nodes (11): ensure_ready(), hal_gpu_available(), hal_gpu_capabilities(), hal_gpu_get_info(), hal_gpu_module_init(), hal_gpu_module_reset(), hal_gpu_null_backend(), hal_gpu_primary() (+3 more)

### Community 125 - "API Service Registry"
Cohesion: 0.23
Nodes (14): xenus_app_info_t, clear_services(), register_builtins(), xenus_app_info(), xenus_app_init(), xenus_app_is_running(), xenus_app_shutdown(), xenus_service_call() (+6 more)

### Community 126 - "Protocol Visibility Events — CrossingEvent"
Cohesion: 0.15
Nodes (10): CrossingEvent, Unknown, NotifyMode, Grab, Normal, Ungrab, Unknown, WhileGrabbed (+2 more)

### Community 127 - " — Bottom Panel / Taskbar"
Cohesion: 0.19
Nodes (15): Bottom Panel / Taskbar, Clock and Date Widget (16:49 / Oct 03), Flat Dark Blue-Gray Root Background, XENUS Desktop Screenshot (1024x768), Panel Grid Launcher Button, Menu Entry 'Applications', Menu Entry 'Log out', Menu Entry 'Run command...' (+7 more)

### Community 128 - "DNS Test Bench"
Cohesion: 0.28
Nodes (15): bench_parse(), compare_buffers(), main(), put_name(), read_u16(), ref_build_query(), ref_parse_response(), ref_skip_name() (+7 more)

### Community 129 - "Rlib C API Types — xr_extension_info_t"
Cohesion: 0.25
Nodes (14): c_name(), write_out(), xr_alloc_named_color(), xr_connection_open(), xr_extension_info_t, xr_font_open(), xr_get_atom_name(), xr_intern_atom() (+6 more)

### Community 130 - "Security Audit Log"
Cohesion: 0.21
Nodes (10): event_ok(), xenus_audit_clear(), xenus_audit_count(), xenus_audit_event_name(), xenus_audit_get(), xenus_audit_log(), xenus_audit_total(), ensure_defaults() (+2 more)

### Community 131 - "Rlib Font Info ABI"
Cohesion: 0.14
Nodes (14): xr_font_info, all_chars_exist, ascent, default_char, descent, draw_direction, max_ascent, max_byte1 (+6 more)

### Community 132 - "Rlib Test Extensions"
Cohesion: 0.23
Nodes (10): AuthSource, Default, File, None, ConnectionOptions, disconnect_surfaces_errors_without_panicking_or_wedging(), finish_setup(), options() (+2 more)

### Community 133 - "Rlib Setup Info"
Cohesion: 0.21
Nodes (13): BitmapBitOrder, LeastSignificant, MostSignificant, DepthInfo, ImageByteOrder, LsbFirst, MsbFirst, MAX_SETUP_RESPONSE_BYTES (+5 more)

### Community 134 - "API Version & Logging — xenus_log_set_sink()"
Cohesion: 0.21
Nodes (5): xenus_log_sink_t, xenus_status_t, xenus_net_family_t, xenus_net_info_t, xenus_log_set_sink()

### Community 135 - "Rlib Event Decoding Tests"
Cohesion: 0.44
Nodes (12): focus_keymap_and_expose_events_decode(), generic_event_validates_total_length_and_borrows_extra_data(), graphics_noexpose_visibility_and_structural_events_decode(), i16le(), key_press_decodes_wire_fields_and_send_event_bit(), key_release_button_motion_and_crossing_events_decode(), malformed_events_are_rejected(), p() (+4 more)

### Community 136 - "Core Runner & Process — AppsState"
Cohesion: 0.26
Nodes (8): APPS_STATE, AppsState, CORE, Global, PROC_STATE, ProcState, System, SYSTEM

### Community 137 - "Android Bluetooth Backend"
Cohesion: 0.33
Nodes (8): android_bt_adapter_count(), android_bt_adapter_get(), android_bt_get_powered(), android_bt_probe(), android_bt_set_discovery(), android_bt_set_powered(), hal_backend_bluetooth_android(), lin()

### Community 138 - "Xenus Event Struct"
Cohesion: 0.17
Nodes (12): xenus_event, code, height, id, state, text, time_ms, type (+4 more)

### Community 139 - "Rlib Auth Tests"
Cohesion: 0.29
Nodes (7): be16(), NEXT, parses_xauthority_and_redacts_cookie_in_debug(), push_record(), rejects_oversized_or_missing_xauthority_files(), rejects_truncated_xauthority_records(), temp_path()

### Community 140 - "Rlib Status Codes"
Cohesion: 0.18
Nodes (11): xr_status, XR_ERR_ARG, XR_ERR_BUFFER, XR_ERR_CONNECTION, XR_ERR_DISPLAY, XR_ERR_INTERNAL, XR_ERR_PROTOCOL, XR_ERR_QUEUE (+3 more)

### Community 141 - "Protocol Notify Detail"
Cohesion: 0.18
Nodes (10): NotifyDetail, Ancestor, Inferior, None, Nonlinear, NonlinearVirtual, Pointer, PointerRoot (+2 more)

### Community 142 - "Extension Registry"
Cohesion: 0.31
Nodes (6): ExtensionRegistry, XkbSupport, Supported, Unsupported, XkbVersion, QueryExtensionReply

### Community 143 - "API Version & Logging — xenus_api_version_string()"
Cohesion: 0.36
Nodes (9): xenus_log_level_t, xenus_api_version_string(), xenus_log(), xenus_log_level_name(), xenus_logf(), xenus_strerror(), xenus__scanner_watch_dir(), log_sink() (+1 more)

### Community 144 - "Clipboard UI — clipboard_count()"
Cohesion: 0.20
Nodes (9): time, clipboard_count(), clipboard_init(), clipboard_open(), clipboard_shutdown(), main(), owner_client(), request_client() (+1 more)

### Community 145 - "Rlib Grab Tests — big_requests_absent()"
Cohesion: 0.40
Nodes (7): big_requests_absent(), connect(), extension_queries_are_cached_per_name(), supported(), xkb_absence_and_rejected_use_extension_are_graceful(), xkb_malformed_and_wrong_length_replies_are_rejected(), xkb_query_uses_minimal_use_extension_wire_and_caches_version()

### Community 146 - " — Bottom Panel with Tasklist and Status Area"
Cohesion: 0.36
Nodes (8): Bottom Panel with Tasklist and Status Area, Clock/Date Status Widget (16:41, 0ct 03), Launcher/Hub Grid Button (far-left panel), Tasklist Active-Window Highlight, Window: 'build Â· sode' (build terminal/log), Window: 'editor Â· notes.txt', WM Titlebar Decorations (minimize/maximize/close glyphs), XENUS Desktop Session Screenshot

### Community 147 - "Install Test Script"
Cohesion: 0.40
Nodes (8): bad(), do_install(), do_repair(), do_uninstall(), do_verify(), ok(), same_file(), install_test.sh script

### Community 148 - "Protocol Configure Events"
Cohesion: 0.22
Nodes (8): ConfigureRequestEvent, StackMode, Above, Below, BottomIf, Opposite, TopIf, Unknown

### Community 149 - " — Clock Widget (16:46 / Oct 03)"
Cohesion: 0.36
Nodes (7): Clock Widget (16:46 / Oct 03), screenshot-menu.png — XENUS desktop with start menu open, notes.txt Editor Window (empty document surface), Start Menu (Terminal / Editor / Files with submenu chevrons), System Tray (network, volume, battery indicators), Taskbar (bottom panel with launcher button and active window button), Window Titlebar with minimize / maximize / close controls

### Community 150 - " — XENUS Desktop Screenshot (dark navy wallpaper, black bottom panel)"
Cohesion: 0.33
Nodes (8): Bottom panel (workspace launcher, tray icons, clock, date), XENUS dark-navy + black panel + gold accent visual identity, Centered titled error dialog frame with single OK button, No terminal found error dialog, Tray status indicators (network, volume, lock, battery), Bottom-left 3x3 workspace grid launcher button, XENUS Desktop Screenshot (dark navy wallpaper, black bottom panel), xterm / installed terminal emulator dependency

### Community 151 - "Bugfix Verify Script"
Cohesion: 0.33
Nodes (7): bad(), DISPLAY, HOME, ok(), pix(), bugfix_verify.sh script, shot()

### Community 152 - "Rlib Integration Test — xenus_window_attrs"
Cohesion: 0.25
Nodes (8): xenus_window_attrs, background, height, override_redirect, title, width, x, y

### Community 154 - "Clipboard UI — cl_convert()"
Cohesion: 0.25
Nodes (8): cl_convert(), cl_ensure_conn(), cl_hist_push(), cl_now_ms(), clipboard_copy(), clipboard_paste(), clipboard_paste_primary(), clipboard_read()

### Community 155 - "Rlib Arc ABI"
Cohesion: 0.29
Nodes (7): xr_arc, angle1, angle2, height, width, x, y

### Community 156 - "Rlib Integration Test — event_tap()"
Cohesion: 0.52
Nodes (6): xr_connection_t, event_tap(), main(), test_connection_and_extensions(), test_graphics_and_images(), test_properties_fonts_focus()

### Community 157 - "X11 Protocol Encoding — GcMask"
Cohesion: 0.33
Nodes (3): GcMask, .ALL, .EMPTY

### Community 158 - "Protocol Colormap Events"
Cohesion: 0.29
Nodes (5): ColormapNotifyEvent, ColormapState, Installed, Uninstalled, Unknown

### Community 159 - "Protocol Mapping Events"
Cohesion: 0.29
Nodes (6): MappingNotifyEvent, MappingRequest, Keyboard, Modifier, Pointer, Unknown

### Community 160 - "Protocol Property Events"
Cohesion: 0.29
Nodes (5): PropertyNotifyEvent, PropertyState, Deleted, NewValue, Unknown

### Community 161 - "Protocol Visibility Events — VisibilityEvent"
Cohesion: 0.29
Nodes (6): VisibilityEvent, VisibilityState, FullyObscured, PartiallyObscured, Unknown, Unobscured

### Community 162 - "Clipboard UI — cl_handle_request()"
Cohesion: 0.33
Nodes (4): cl_handle_request(), cl_is_ascii(), cl_send_notify(), clipboard_handle_event()

### Community 163 - "BIOS UI Test Script"
Cohesion: 0.52
Nodes (5): bad(), HOME, log(), ok(), bios_ui_test.sh script

### Community 164 - "Rlib Shape Extents ABI"
Cohesion: 0.33
Nodes (6): xr_rectangle_t, xr_shape_extents, bounding, bounding_shaped, clip, clip_shaped

### Community 165 - "Rlib Server Error ABI"
Cohesion: 0.33
Nodes (6): xr_server_error, error_code, major_opcode, minor_opcode, resource_id, sequence

### Community 166 - " — 'Some of Firefox's security features may offer less protection on your current operating system' notice bar"
Cohesion: 0.40
Nodes (4): 'Some of Firefox's security features may offer less protection on your current operating system' notice bar, Mozilla Firefox window running on XENUS (file:///etc/hostname), Rendered /etc/hostname content: 'localhost.localdomain', XENUS bottom panel with Firefox window entry and clock 18:21 / Oct 03

### Community 167 - "Screenshot Script"
Cohesion: 0.40
Nodes (4): DISPLAY, HOME, shoot2.sh script, shot()

### Community 168 - "Rlib Extension Info ABI"
Cohesion: 0.40
Nodes (5): xr_extension_info, first_error, first_event, major_opcode, present

### Community 169 - "Rlib Rectangle ABI"
Cohesion: 0.40
Nodes (5): xr_rectangle, height, width, x, y

### Community 170 - "Rlib Segment ABI"
Cohesion: 0.40
Nodes (5): xr_segment, x1, x2, y1, y2

### Community 171 - "Rlib XKB Info ABI"
Cohesion: 0.40
Nodes (5): xr_xkb_info, extension_present, major, minor, supported

### Community 172 - "Protocol Client Message"
Cohesion: 0.40
Nodes (5): ClientMessageData, Bytes, Longs, Shorts, ClientMessageEvent

### Community 173 - "Protocol Window Class"
Cohesion: 0.40
Nodes (5): WindowClass, CopyFromParent, InputOnly, InputOutput, Unknown

### Community 174 - "Screenshot Helper"
Cohesion: 0.40
Nodes (3): DISPLAY, HOME, shoot.sh script

### Community 175 - "Docs — Checksummed install manifest"
Cohesion: 0.67
Nodes (4): Checksummed install manifest, Native installation (xenus-installer), Safe uninstall, xenus-installer

### Community 176 - "Rlib Drawable ABI"
Cohesion: 0.50
Nodes (4): xr_drawable, handle, kind, reserved

### Community 177 - "Rlib GC Config ABI"
Cohesion: 0.50
Nodes (4): xr_gc_config, mask, value_count, values

### Community 178 - "Rlib RGB ABI"
Cohesion: 0.50
Nodes (4): xr_rgb, blue, green, red

## Ambiguous Edges - Review These
- `notes.txt Application Window` → `Panel Status Indicators (network, volume, clipboard)`  [AMBIGUOUS]
  screenshot-desktop.png · relation: conceptually_related_to
- `'Some of Firefox's security features may offer less protection on your current operating system' notice bar` → `Rendered /etc/hostname content: 'localhost.localdomain'`  [AMBIGUOUS]
  screenshot-firefox.png · relation: conceptually_related_to
- `No terminal found error dialog` → `Bottom panel (workspace launcher, tray icons, clock, date)`  [AMBIGUOUS]
  screenshot-missing.png · relation: conceptually_related_to
- `Clock/Date Status Widget (16:41, 0ct 03)` → `Titlebar Mojibake ('Ã¢Â·Â') Encoding Artifact`  [AMBIGUOUS]
  screenshot.png · relation: conceptually_related_to

## Knowledge Gaps
- **458 isolated node(s):** `name`, `version`, `description`, `author`, `version_major` (+453 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1171 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **14 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Client` connect `Rlib Client Core` to `Focus & Keyboard Input — InputError`, `Focus & Keyboard Input — FocusState`, `Rlib Window Specs`, `Protocol Reply Decoding — ShapeState`, `Rlib Graphics Protocol Tests`, `Rlib Test Extensions`, `Rlib Grab Tests — ambiguous_ungrab_flush_marks_ownership_uncertain_and_release_attempts_both()`, `Rlib Graphics Tests`, `Extension Registry`, `Rlib Grab Tests — big_requests_absent()`, `Rlib Resource Manager`, `Rlib Connection Layer — Connection`, `Rlib C API Types — CConnection`, `Rlib C API Types — xr_event_t`, `Event Queue`?**
  _High betweenness centrality (0.021) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `Client` (e.g. with `ShapeState` and `ExtensionRegistry`) actually correct?**
  _`Client` has 2 INFERRED edges - model-reasoned connections that need verification._
- **What connects `name`, `version`, `description` to the rest of the system?**
  _458 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Rlib Client Core` be split into smaller, more focused modules?**
  _Cohesion score 0.04787369493251846 - nodes in this community are weakly interconnected._
- **Why does `PATH` connect `Xauthority Auth` to `Installer Manifest`, `Rlib Mock Support`, `App Discovery & Launcher`, `Syscalls & Utilities`, `Core Runner & Process — Core`, `Core Process Info — SysInfo`, `Desktop Wallpaper`, `Desktop Util Helpers`, `Desktop File Operations`, `Desktop Session Autostart`?**
  _High betweenness centrality (0.020) - this node is a cross-community bridge._

### Low-confidence Hints
_AMBIGUOUS edges — the extractor was unsure. Verify before acting on these._

- **What is the exact relationship between `notes.txt Application Window` and `Panel Status Indicators (network, volume, clipboard)`?**
  _Edge tagged AMBIGUOUS (relation: conceptually_related_to) - confidence is low._
- **What is the exact relationship between `'Some of Firefox's security features may offer less protection on your current operating system' notice bar` and `Rendered /etc/hostname content: 'localhost.localdomain'`?**
  _Edge tagged AMBIGUOUS (relation: conceptually_related_to) - confidence is low._