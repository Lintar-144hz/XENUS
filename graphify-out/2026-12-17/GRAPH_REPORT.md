# Graph Report - xenus  (2026-12-17)

## Corpus Check
- 253 files · ~322,247 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 27 file(s) not represented in the graph (top: (none) 19, .sample 1, .1 1)

## Summary
- 5812 nodes · 17539 edges · 182 communities (170 shown, 12 thin omitted)
- Extraction: 85% EXTRACTED · 15% INFERRED · 0% AMBIGUOUS · INFERRED: 2645 edges (avg confidence: 0.84)
- Token cost: 0 input · 0 output

## Community Hubs (Navigation)
- Rlib C API Types
- X11 Protocol Encoding
- Desktop Window Manager
- UI Widgets & Control Center
- Core Config Manager
- Core Plugin Manager
- Rlib Client Core
- Protocol Reply Decoding
- Event Bridging
- Focus & Keyboard Input
- Syscalls & Utilities
- File Manager
- Core Runner & Process
- HAL Linux Backends
- Desktop D-Bus Notifications
- App Discovery & Launcher
- Config Load & Menu Defaults
- Security Cache & Pump
- Auth Screen Rendering
- Xlib Event Types
- Settings Panel
- Rlib Connection Layer
- Core Runner Utilities
- Overlay Window Manager
- Desktop Config Specs
- BIOS Driver
- Input State & Grab
- Core Auth Failures
- DNS & Nameserver API
- Command Menu
- Config Channels
- Rlib Resource Manager
- Clipboard UI
- Dock Animations
- BIOS Backup & Restore
- Installer Manifest
- Test Harness Helpers
- Core Config Channels
- Notification Actions
- Rlib Grab Tests
- Core Process Info
- Rlib Graphics Client
- Event Queue
- Hardware Probe
- Security Probe & Limits
- X11 Setup & Cursors
- Security Scan Headers
- Rlib Window Specs
- Plugin Loader
- Connection IO Actions
- Xauthority Auth
- Scrollable Panel Helpers
- Desktop Icon Layout
- BIOS Draw & Validation
- UCore DNS
- App Registry
- Rlib Server Errors
- Desktop Clipboard
- Desktop File Operations
- Protocol Event Decoding
- Session Config & File Utils
- Desktop Session Autostart
- Panel Layout
- Security Audit Store
- Desktop Tray
- Plugin ABI
- Panel Bar & Notifications
- UCore Cache
- Rlib Graphics Protocol Tests
- Security Capability Enforcement
- Rlib Event ABI
- API Event Bus
- Tools Symbol Scanner
- Cache Tests
- Rlib Grab Replies
- Config Channels Tests
- API Service Registry
- Desktop Tray State
- Rlib ABI Runtime
- Notification Service
- Rlib Setup Info
- Desktop Settings Snapshot
- Security GUI
- Event Queue Tests
- Setup Response Parsing
- Protocol Event Parsers
- Ref Test Helpers
- Display Connection
- Desktop Util Helpers
- HAL Bluetooth
- Resource Limits
- API Window Slots
- Status Indicators
- Security Test Helpers
- Desktop Dialog
- Protocol Visibility Events
- Geometry Test Runner
- Geometry ASAN Tests
- Geometry UBSAN Tests
- Security Audit Ops
- Rlib Mock Support
- Desktop Wallpaper
- UI Text Drawing
- HAL Audio API
- HAL Backend Selection
- API Version & Logging
- Desktop X Property Helpers
- Rlib Screen Info ABI
- Graphics Image Math
- UCore Wallpaper
- Android Audio Backend
- BIOS Detection
- Tray Widget
- Rlib Connection Mock Tests
- Rlib Test Extensions
- API Config Table
- Settings Config Schema
- Rlib Integration Test
- Rlib Window Config ABI
- Rlib Graphics Tests
- Security Audit Log
- Cache Benchmarks
- Recovery Tool
- HAL Test Utilities
- HAL GPU API
- BIOS Config Diff
- DNS Test Bench
- HAL Init Dispatch
- Rlib Reply Decoder Tests
- Rlib Font Info ABI
- Rlib Event Queue Tests
- Rlib Event Decoding Tests
- Android Bluetooth Backend
- Xenus Event Struct
- Connection Setup IO
- Rlib Benchmarks
- HAL Test Fixtures
- Rlib Auth Tests
- Security Capability Checks
- Rlib Status Codes
- Protocol Notify Detail
- Extension Registry
- Install Test Script
- Protocol Packet Types
- Protocol Configure Events
- Bugfix Verify Script
- Rlib Stage3 Example
- Plugin Info ABI
- Protocol Reader
- Rlib Arc ABI
- Protocol Circulate Events
- Protocol Colormap Events
- Protocol Mapping Events
- Protocol Property Events
- BIOS UI Test Script
- Rlib Shape Extents ABI
- Rlib Server Error ABI
- Screenshot Script
- Config Header Types
- Rlib Extension Info ABI
- Rlib Rectangle ABI
- Rlib Segment ABI
- Rlib XKB Info ABI
- Protocol Client Message
- Protocol Backing Store
- Protocol Window Class
- Screenshot Helper
- Desktop Config Value Types
- Rlib Drawable ABI
- Rlib GC Config ABI
- Rlib RGB ABI
- Rlib Cargo Packages
- Threat Lab Test
- Desktop Cargo Package
- Installer Cargo Package
- UCore Cargo Package
- UCore Global Cell
- UCore Global Cell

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
- `xenus_cfg_source()` --references--> `xenus_cfg_source_t`  [EXTRACTED]
  src/config_manager.c → include/xenus/config_manager.h
- `xenus_channels_manager()` --references--> `xenus_config_manager_t`  [EXTRACTED]
  src/config_channels.c → include/xenus/config_manager.h
- `xenus_window_create()` --references--> `xenus_window_attrs_t`  [EXTRACTED]
  src/api/window.c → include/xenus/window.h
- `auth_now_ms()` --calls--> `time`  [INFERRED]
  src/auth_screen.c → rust/rlib/include/xenus_rlib.h
- `write_previous_backup()` --calls--> `time`  [INFERRED]
  src/bios/bios_config.c → rust/rlib/include/xenus_rlib.h

## Import Cycles
- 1-file cycle: `rust/rlib/src/connection/transport.rs -> rust/rlib/src/connection/transport.rs`
- 1-file cycle: `rust/ucore/src/util.rs -> rust/ucore/src/util.rs`
- 2-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 2-file cycle: `rust/rlib/src/connection/auth.rs -> rust/rlib/src/connection/mod.rs -> rust/rlib/src/connection/auth.rs`
- 3-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/protocol/reply.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 3-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/protocol/request.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 4-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/connection/mod.rs -> rust/rlib/src/protocol/reply.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 4-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/connection/mod.rs -> rust/rlib/src/protocol/request.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`
- 4-file cycle: `rust/rlib/src/client.rs -> rust/rlib/src/input.rs -> rust/rlib/src/protocol/reply.rs -> rust/rlib/src/graphics.rs -> rust/rlib/src/client.rs`

## Communities (182 total, 12 thin omitted)

### Community 0 - "Rlib C API Types"
Cohesion: 0.05
Nodes (133): arg_err(), c_name(), CConnection, char_width(), client_err(), conn(), convert_arcs(), copy_common() (+125 more)

### Community 1 - "X11 Protocol Encoding"
Cohesion: 0.05
Nodes (141): EncodeError, BigRequestsRequired, FieldTooLong, InvalidDataLength, InvalidFormat, InvalidValue, LengthOverflow, UnalignedRequest (+133 more)

### Community 2 - "Desktop Window Manager"
Cohesion: 0.04
Nodes (109): desk_drag(), desk_hit(), desk_icon_menu(), desktop_button(), desktop_expose(), desktop_motion(), dock_raise(), grab_key() (+101 more)

### Community 3 - "UI Widgets & Control Center"
Cohesion: 0.05
Nodes (111): cc_action(), cc_apply_accent(), cc_apply_theme(), cc_bold(), cc_draw(), cc_hit(), cc_hit_at(), cc_icon_wifi() (+103 more)

### Community 4 - "Core Config Manager"
Cohesion: 0.07
Nodes (93): ascii_ieq(), bytes_of(), cbytes(), CfgEntry, CfgManager, CfgSpec, channel_key(), CHANNEL_LEN (+85 more)

### Community 5 - "Core Plugin Manager"
Cohesion: 0.05
Nodes (80): ABI_VERSION, access(), AUDIT_CAPABILITY_DENIED, AUDIT_CAPABILITY_GRANTED, CAP_PLUGIN_DEFAULT, copy_cstr(), DESC_LEN, dlclose() (+72 more)

### Community 6 - "Rlib Client Core"
Cohesion: 0.06
Nodes (20): check_sequence(), Client, ClientError, Connection, Display, Encode, EventQueue, Input (+12 more)

### Community 7 - "Protocol Reply Decoding"
Cohesion: 0.06
Nodes (97): ShapeState, MAX_ATOM_CACHE_ENTRIES, PROPERTY_CHUNK_WORDS, DecodeError, InvalidLength, InvalidPacketType, InvalidValue, LengthOverflow (+89 more)

### Community 8 - "Event Bridging"
Cohesion: 0.04
Nodes (74): have(), is_gui(), API_EVENT_CUSTOM, ApiEvent, bridge(), emit(), log_dnd(), poll() (+66 more)

### Community 9 - "Focus & Keyboard Input"
Cohesion: 0.03
Nodes (62): BUTTON1_MASK, BUTTON2_MASK, BUTTON3_MASK, BUTTON4_MASK, BUTTON5_MASK, BUTTON_1_MASK, BUTTON_1_MOTION_MASK, BUTTON_2_MASK (+54 more)

### Community 10 - "Syscalls & Utilities"
Cohesion: 0.05
Nodes (68): is_critical(), access(), access_ok(), Buf<N>, c_array_to_vec(), clock_gettime(), CLOCK_MONOTONIC, close() (+60 more)

### Community 11 - "File Manager"
Cohesion: 0.07
Nodes (70): fm_button(), fm_cache_sync(), fm_cd(), fm_cd_parent(), fm_clipboard_set(), fm_close(), fm_close_done(), fm_collect() (+62 more)

### Community 12 - "Core Runner & Process"
Cohesion: 0.03
Nodes (75): xenus_core_load(), xenus_core_log_entries(), xenus_core_modules(), xenus_core_process_launched(), entries(), snapshot(), launched(), APPS_STATE (+67 more)

### Community 13 - "HAL Linux Backends"
Cohesion: 0.06
Nodes (47): android_gpu_count(), android_gpu_get(), android_gpu_probe(), fill_node_info(), open_gpu_node(), add_device(), audio_count(), audio_get() (+39 more)

### Community 14 - "Desktop D-Bus Notifications"
Cohesion: 0.06
Nodes (52): authenticate(), available(), build_message(), BUS_NAME, BUS_PATH, call_blocking(), connect_bus(), emit_signal() (+44 more)

### Community 15 - "App Discovery & Launcher"
Cohesion: 0.05
Nodes (70): APP_DIRS, autostart(), base_name(), BROWSERS, cmp_ci(), contains_ci(), correlate(), detect() (+62 more)

### Community 16 - "Config Load & Menu Defaults"
Cohesion: 0.05
Nodes (62): auth_screen_active(), clipboard_cleanup(), add_menu_entry(), config_add_defaults_menu(), config_apply_accent(), config_apply_theme(), config_defaults(), config_load() (+54 more)

### Community 17 - "Security Cache & Pump"
Cohesion: 0.07
Nodes (60): xenus_scan_mode_t, xenus_scan_result_t, xenus_security_pending(), xenus_security_pump(), xenus_security_watch_fd(), xenus_security_watch_stop(), acc_add(), cache_clear() (+52 more)

### Community 18 - "Auth Screen Rendering"
Cohesion: 0.09
Nodes (59): auth_caret_on(), auth_layout(), auth_now_ms(), auth_screen_close(), auth_screen_draw(), auth_screen_handle_event(), auth_screen_open(), auth_screen_tick() (+51 more)

### Community 19 - "Xlib Event Types"
Cohesion: 0.10
Nodes (58): open(), BUTTON1_MASK, BUTTON_PRESS, CLIENT_MESSAGE, CONFIGURE_NOTIFY, CONTROL_MASK, CURRENT_TIME, DESTROY_NOTIFY (+50 more)

### Community 20 - "Settings Panel"
Cohesion: 0.11
Nodes (52): settings_button(), settings_close(), settings_expose(), settings_key(), settings_motion(), settings_redraw(), settings_toggle(), st_about() (+44 more)

### Community 21 - "Rlib Connection Layer"
Cohesion: 0.07
Nodes (24): build_setup_request(), Connection, ConnectionError, Auth, Closed, Connect, Decode, Display (+16 more)

### Community 22 - "Core Runner Utilities"
Cohesion: 0.09
Nodes (55): access(), close(), dup2(), EINTR, ERR_ARG, ERR_EMPTY, ERR_EXEC, ERR_FORK (+47 more)

### Community 23 - "Overlay Window Manager"
Cohesion: 0.09
Nodes (47): fm_hide(), security_gui_hide(), security_gui_show(), settings_hide(), settings_show(), system_center_hide(), system_center_show(), internal_index() (+39 more)

### Community 24 - "Desktop Config Specs"
Cohesion: 0.10
Nodes (53): bind(), boolean(), build_specs(), CfgSpec, channels(), choice(), cstring(), DISPLAY_SPECS (+45 more)

### Community 25 - "BIOS Driver"
Cohesion: 0.09
Nodes (51): xenus_bios_engine_touch(), activate_row(), adjust_boot(), alloc_color(), android_available(), android_desc(), android_flag(), android_label() (+43 more)

### Community 26 - "Input State & Grab"
Cohesion: 0.06
Nodes (18): GrabOwnership, GrabOwnershipState, None, Owned, Uncertain, InputState, Modifier, .ALL (+10 more)

### Community 27 - "Core Auth Failures"
Cohesion: 0.12
Nodes (50): auth_clear_failures(), auth_ct_equal(), auth_fail_path(), auth_generate_recovery_key(), auth_hash_valid(), auth_load_failures(), auth_now_ms(), auth_password_ok() (+42 more)

### Community 28 - "DNS & Nameserver API"
Cohesion: 0.12
Nodes (49): xenus_net_addr_t, xenus_net_config_t, xenus_net_family_t, xenus_net_info_t, add_nameserver(), addr_from_text(), discover_nameservers(), dns_next_id() (+41 more)

### Community 29 - "Command Menu"
Cohesion: 0.10
Nodes (46): app_icon_kind(), cmd_draw(), cmd_expose(), cmd_hide(), cmd_key(), cmd_run_line(), cmd_show(), cmd_submit() (+38 more)

### Community 30 - "Config Channels"
Cohesion: 0.09
Nodes (44): define_channels(), xenus_channels_get(), xenus_channels_get_int(), xenus_channels_get_string(), xenus_channels_load(), xenus_channels_manager(), xenus_channels_ready(), xenus_channels_reload() (+36 more)

### Community 31 - "Rlib Resource Manager"
Cohesion: 0.06
Nodes (17): Font, LiveResource, ResourceError, Exhausted, InvalidSetup, StaleHandle, WrongGeneration, WrongKind (+9 more)

### Community 32 - "Clipboard UI"
Cohesion: 0.08
Nodes (39): cl_action(), cl_age(), cl_convert(), cl_draw(), cl_ensure_conn(), cl_flatten(), cl_handle_request(), cl_hist_push() (+31 more)

### Community 33 - "Dock Animations"
Cohesion: 0.09
Nodes (39): app_initial(), dock_anim_step(), dock_anim_target(), dock_anim_to(), dock_animations_changed(), dock_app_anchor(), dock_button_press(), dock_client_anchor() (+31 more)

### Community 34 - "BIOS Backup & Restore"
Cohesion: 0.14
Nodes (46): xenus_bios_config_t, xenus_bios_engine_t, add_issue(), backup_name_match(), config_home(), copy_file(), copy_str(), load_runtime() (+38 more)

### Community 35 - "Installer Manifest"
Cohesion: 0.14
Nodes (38): absolute(), build_items(), checked_destination(), cmd_install(), cmd_repair(), cmd_status(), cmd_uninstall(), cmd_verify() (+30 more)

### Community 36 - "Test Harness Helpers"
Cohesion: 0.08
Nodes (14): command_exists(), display_ready(), executable(), find_bios(), main(), sleep_ms(), start_termux_x11(), join_path() (+6 more)

### Community 37 - "Core Config Channels"
Cohesion: 0.13
Nodes (46): xenus_cfg_entry_t, xenus_cfg_spec_t, xenus_config_manager_t, xenus_channels_reset_channel(), ascii_alpha(), ascii_digit(), ascii_ieq(), channel_key() (+38 more)

### Community 38 - "Notification Actions"
Cohesion: 0.09
Nodes (33): control_center_hide(), control_center_key(), control_center_open(), control_center_toggle(), control_center_window(), fm_open(), fm_window(), handle_key_press() (+25 more)

### Community 39 - "Rlib Grab Tests"
Cohesion: 0.17
Nodes (43): big_requests_absent(), connect(), extension_queries_are_cached_per_name(), xkb_absence_and_rejected_use_extension_are_graceful(), xkb_malformed_and_wrong_length_replies_are_rejected(), xkb_query_uses_minimal_use_extension_wire_and_caches_version(), ambiguous_ungrab_flush_marks_ownership_uncertain_and_release_attempts_both(), change_keyboard_mapping_encodes_exactly_and_rejects_bad_counts() (+35 more)

### Community 40 - "Core Process Info"
Cohesion: 0.11
Nodes (45): xenus_core_process_get(), xenus_core_processes(), xenus_core_sysinfo(), mod_process_init(), get(), hist_lookup(), hist_store(), note_launch() (+37 more)

### Community 41 - "Rlib Graphics Client"
Cohesion: 0.13
Nodes (9): check_positive_dimension(), Client, Drawable, Pixmap, Root, Window, GetImageResult, GraphicsContext (+1 more)

### Community 42 - "Event Queue"
Cohesion: 0.07
Nodes (14): Graphics, Resource, EVENT_TYPE_EXPOSE, EVENT_TYPE_MOTION_NOTIFY, EventQueue, EventQueueConfig, EventQueueError, Decode (+6 more)

### Community 43 - "Hardware Probe"
Cohesion: 0.14
Nodes (43): launch(), xenus_core_brightness_set(), xenus_core_hardware(), xenus_core_services(), airplane_set(), bluetooth_controllable(), bluetooth_set(), bluetooth_sysfs() (+35 more)

### Community 44 - "Security Probe & Limits"
Cohesion: 0.08
Nodes (32): xenus_notification, body, id, time_ms, title, xenus_sandbox_tier_t, apply_rlimits(), copy_file() (+24 more)

### Community 45 - "X11 Setup & Cursors"
Cohesion: 0.06
Nodes (28): xenus_core_app_t, xenus_core_event_cb, xenus_core_event_t, xenus_core_hardware_t, xenus_core_launch_t, xenus_core_load_t, xenus_core_log_entry_t, xenus_core_meminfo_t (+20 more)

### Community 46 - "Security Scan Headers"
Cohesion: 0.05
Nodes (41): xenus_audit_entry, detail, event, risk, subject, xenus_audit_entry_t, time_ms, xenus_audit_event_t (+33 more)

### Community 47 - "Rlib Window Specs"
Cohesion: 0.11
Nodes (30): CreateWindowSpec, WindowAttributes, WindowConfig, atom_name_reply(), atoms_property_formats_large_property_chunks_and_delete_use_exact_wire(), attributes_reply(), connect(), expected_change_attributes() (+22 more)

### Community 48 - "Plugin Loader"
Cohesion: 0.12
Nodes (33): xenus_logf(), info_min_size(), set_err(), xenus_loader_close(), xenus_loader_open(), xenus_loader_start(), xenus_loader_stop(), drop_caps() (+25 more)

### Community 49 - "Connection IO Actions"
Cohesion: 0.08
Nodes (21): BufferedIo<S>, handles_partial_reads_timeouts_and_eof_without_losing_bytes(), preserves_output_across_partial_writes_and_timeouts(), ReadAction, Data, Eof, Interrupted, WouldBlock (+13 more)

### Community 50 - "Xauthority Auth"
Cohesion: 0.09
Nodes (23): AUTH_NAME, AuthCookie, AuthEntry, AuthError, DuplicateName, FileTooLarge, Io, Malformed (+15 more)

### Community 51 - "Scrollable Panel Helpers"
Cohesion: 0.17
Nodes (35): content_w(), content_x(), line_color(), muted(), sc_bold(), sc_btn(), sc_btn_at(), sc_card() (+27 more)

### Community 52 - "Desktop Icon Layout"
Cohesion: 0.12
Nodes (36): bottom_limit(), cell_taken(), clamp_pos(), desk_clear(), desk_clear_all(), desk_draw_glyph(), desk_kind_color(), desk_load_layout() (+28 more)

### Community 53 - "BIOS Draw & Validation"
Cohesion: 0.26
Nodes (38): baseline_in(), collect_validation(), content_top(), content_w(), content_x(), copy_str(), draw_all(), draw_android() (+30 more)

### Community 54 - "UCore DNS"
Cohesion: 0.11
Nodes (33): DNS_A, DNS_AAAA, DNS_CLASS_IN, DNS_RCODE_NXDOMAIN, ERR_ARG, ERR_RESOLVE, format_v4(), format_v6() (+25 more)

### Community 55 - "App Registry"
Cohesion: 0.10
Nodes (29): apps_browser(), apps_editor(), apps_file_kind(), apps_filemanager(), apps_free(), apps_have(), apps_imageviewer(), apps_mediaplayer() (+21 more)

### Community 56 - "Rlib Server Errors"
Cohesion: 0.06
Nodes (25): map_server_error(), _map_server_error(), ServerError, ServerErrorCode, BadAccess, BadAlloc, BadAtom, BadColormap (+17 more)

### Community 57 - "Desktop Clipboard"
Cohesion: 0.11
Nodes (30): CLIP, ClipboardState, copy_paste_error(), get(), handle_clear(), handle_event(), handle_notify(), handle_request() (+22 more)

### Community 58 - "Desktop File Operations"
Cohesion: 0.15
Nodes (32): cancelled(), clear_error(), copy(), copy_file(), copy_tree(), delete(), devices(), errno_code() (+24 more)

### Community 59 - "Protocol Event Decoding"
Cohesion: 0.10
Nodes (37): decode_event(), decode_generic(), Event, ButtonPress, ButtonRelease, CirculateNotify, CirculateRequest, ClientMessage (+29 more)

### Community 60 - "Session Config & File Utils"
Cohesion: 0.08
Nodes (28): xenus_channels_get_bool(), client_supports_delete(), collect_dir(), command_basename(), command_matches(), ensure_parent(), list_has(), read_autostart() (+20 more)

### Community 61 - "Desktop Session Autostart"
Cohesion: 0.12
Nodes (32): autostart_dirs(), AutostartEntry, clear(), collect_autostart(), desktop_matches(), grant_consent(), load(), MAX_APPS (+24 more)

### Community 62 - "Panel Layout"
Cohesion: 0.13
Nodes (27): clock_text(), Layout, layout(), LAYOUT, localtime_r(), module_visible(), MODULES, MONTHS (+19 more)

### Community 63 - "Security Audit Store"
Cohesion: 0.13
Nodes (28): alloc_entry(), audit_with_meta(), dummy_for(), ensure_dir(), find_by_path(), leaf_ok(), mode_for(), proc_comm() (+20 more)

### Community 64 - "Desktop Tray"
Cohesion: 0.10
Nodes (24): count(), is_available(), MAX_ICONS, PAD, screen_selection(), send_embed_activate(), send_embed_notify(), SLOT (+16 more)

### Community 65 - "Plugin ABI"
Cohesion: 0.09
Nodes (24): xenus_api, xenus_api_t, version_major, version_minor, xenus_app_info, author, description, name (+16 more)

### Community 66 - "Panel Bar & Notifications"
Cohesion: 0.12
Nodes (26): PanelModuleId, notification_center_tick(), notification_center_unread(), bar_menu_pill(), bar_paint_bg(), display_app_name(), format_now(), menubar_h() (+18 more)

### Community 67 - "UCore Cache"
Cohesion: 0.16
Nodes (27): BUDGET_BYTES, Cache, cache(), CACHE, CHECK_MS, EMPTY_SLOT, enforce(), find() (+19 more)

### Community 68 - "Rlib Graphics Protocol Tests"
Cohesion: 0.12
Nodes (18): clear_and_copy_requests_match_exact_wire_layout(), color_requests_match_exact_wire_layout(), drawing_requests_match_exact_wire_layout(), font_and_text_requests_match_exact_wire_layout(), gc_requests_match_exact_wire_layout_and_validate_inputs(), pixmap_and_image_requests_match_exact_wire_layout(), shape_requests_match_exact_wire_layout(), unchanged_on_error() (+10 more)

### Community 69 - "Security Capability Enforcement"
Cohesion: 0.14
Nodes (29): xenus_decision_t, xenus_scan_stats_t, xenus_security_features_t, xenus_capability_enforcement(), copy_resolved(), first_word(), resolve_default_dir(), resolve_target() (+21 more)

### Community 70 - "Rlib Event ABI"
Cohesion: 0.06
Nodes (31): xr_event, atom, border_width, button, count, data, data_len, detail (+23 more)

### Community 71 - "API Event Bus"
Cohesion: 0.14
Nodes (26): ApiBus, ApiEvent, ApiEventFn, ApiSub, bus(), BUS, ERR_ARG, ERR_FULL (+18 more)

### Community 72 - "Tools Symbol Scanner"
Cohesion: 0.14
Nodes (14): git_files(), main(), read(), symbols(), atomic_write(), load_lib(), main(), make_hash() (+6 more)

### Community 73 - "Cache Tests"
Cohesion: 0.12
Nodes (18): cache_now_ms(), find_slot(), mem_available_kb(), xenus_cache_bytes(), xenus_cache_enforce(), xenus_cache_register(), xenus_cache_set(), xenus_cache_tick() (+10 more)

### Community 74 - "Rlib Grab Replies"
Cohesion: 0.09
Nodes (22): Decode, GrabKind, Keyboard, Pointer, GrabMode, Async, Sync, decode_grab_keyboard_reply() (+14 more)

### Community 75 - "Config Channels Tests"
Cohesion: 0.23
Nodes (28): xenus_channels_error(), xenus_channels_init(), xenus_cfg_default_paths(), xenus_cfg_get(), xenus_cfg_get_bool(), xenus_cfg_get_int(), xenus_cfg_init(), xenus_cfg_last_error() (+20 more)

### Community 76 - "API Service Registry"
Cohesion: 0.12
Nodes (23): xenus_app_info_t, xenus_service_fn, xenus_notification_t, clear_services(), register_builtins(), svc_config_get(), svc_notify(), xenus_app_info() (+15 more)

### Community 77 - "Desktop Tray State"
Cohesion: 0.20
Nodes (27): cleanup(), set(), cleanup(), dock(), dpy_ptr(), handle_event(), init(), layout() (+19 more)

### Community 78 - "Rlib ABI Runtime"
Cohesion: 0.07
Nodes (27): xr_arc_t, xr_connection, xr_drawable_t, xr_event_t, xr_extension_info_t, xr_font_info_t, xr_font_t, xr_gc_config_t (+19 more)

### Community 79 - "Notification Service"
Cohesion: 0.15
Nodes (19): xenus_core_log(), notification_service_start(), notification_service_status(), notification_service_stop(), notification_service_tick(), ns_default_timeout_ms(), ns_filter(), ns_find() (+11 more)

### Community 80 - "Rlib Setup Info"
Cohesion: 0.10
Nodes (17): BitmapBitOrder, LeastSignificant, MostSignificant, DepthInfo, ImageByteOrder, LsbFirst, MsbFirst, MAX_SETUP_RESPONSE_BYTES (+9 more)

### Community 81 - "Desktop Settings Snapshot"
Cohesion: 0.20
Nodes (21): blank_snapshot(), collect(), copy_c(), Hardware, NAME_LEN, refresh(), SettingsSnapshot, snapshot() (+13 more)

### Community 82 - "Security GUI"
Cohesion: 0.15
Nodes (21): xenus_audit_clear(), security_gui_button(), security_gui_close(), security_gui_expose(), security_gui_key(), security_gui_motion(), security_gui_redraw(), security_gui_toggle() (+13 more)

### Community 83 - "Event Queue Tests"
Cohesion: 0.15
Nodes (23): xenus_event_fn, xenus_event_t, xenus_event_type_t, xenus_event_clear(), xenus_event_dispatch(), xenus_event_now_ms(), xenus_event_pending(), xenus_event_post() (+15 more)

### Community 84 - "Setup Response Parsing"
Cohesion: 0.17
Nodes (14): parse_setup_response(), parse_success(), SetupError, AuthenticationRequired, ByteOrderMismatch, InvalidPacket, Rejected, SetupReader<'a> (+6 more)

### Community 85 - "Protocol Event Parsers"
Cohesion: 0.10
Nodes (24): ButtonEvent, ConfigureNotifyEvent, CreateNotifyEvent, DestroyNotifyEvent, ExposeEvent, GenericEvent, GraphicsExposeEvent, GravityNotifyEvent (+16 more)

### Community 86 - "Ref Test Helpers"
Cohesion: 0.17
Nodes (21): check(), cmp_menu(), main(), make_exe(), now_ns(), peak_kb(), ref_clean_exec(), ref_copy() (+13 more)

### Community 87 - "Display Connection"
Cohesion: 0.12
Nodes (9): Display, DisplayError, InvalidSyntax, MissingEnvironment, NotUnicode, OutOfRange, Unsupported, parse_decimal_u16() (+1 more)

### Community 88 - "Desktop Util Helpers"
Cohesion: 0.12
Nodes (15): bytes_to_string(), config_home(), cstr_len(), data_home(), ensure_parent(), home(), PATH_MAX, read_bounded() (+7 more)

### Community 89 - "HAL Bluetooth"
Cohesion: 0.20
Nodes (20): hal_audio_module_reset(), ensure_ready(), hal_bluetooth_adapter_count(), hal_bluetooth_available(), hal_bluetooth_capabilities(), hal_bluetooth_get_adapter(), hal_bluetooth_get_powered(), hal_bluetooth_module_reset() (+12 more)

### Community 90 - "Resource Limits"
Cohesion: 0.14
Nodes (19): xenus_resource_limits, cpu_seconds, fsize_bytes, nofile, nproc, ram_bytes, xenus_resource_limits_t, wall_seconds (+11 more)

### Community 91 - "API Window Slots"
Cohesion: 0.28
Nodes (21): xenus_window_t, check_win(), drain_async_errors(), find_slot(), log_rlib_error(), translate(), window_of(), xenus_api_close_display() (+13 more)

### Community 92 - "Status Indicators"
Cohesion: 0.20
Nodes (17): iface_find(), now_ms(), read_file(), refresh(), scan_interfaces(), scan_power(), status_init(), status_invalidate() (+9 more)

### Community 93 - "Security Test Helpers"
Cohesion: 0.17
Nodes (20): xenus_bait_kind_t, xenus_app_is_running(), xenus_security_grant(), xenus_feature_state_name(), child_run(), count_event(), exists(), main() (+12 more)

### Community 94 - "Desktop Dialog"
Cohesion: 0.19
Nodes (17): activate(), Button, button_labels(), cleanup(), close(), DIALOG, DialogState, DIM (+9 more)

### Community 95 - "Protocol Visibility Events"
Cohesion: 0.10
Nodes (16): CrossingEvent, Unknown, NotifyMode, Grab, Normal, Ungrab, Unknown, WhileGrabbed (+8 more)

### Community 96 - "Geometry Test Runner"
Cohesion: 0.20
Nodes (22): active(), bad(), chan(), check(), cleanup(), DISPLAY, dock_icon(), dock_win() (+14 more)

### Community 97 - "Geometry ASAN Tests"
Cohesion: 0.19
Nodes (21): active(), bad(), chan(), check(), DISPLAY, dock_icon(), dock_win(), geom_h() (+13 more)

### Community 98 - "Geometry UBSAN Tests"
Cohesion: 0.19
Nodes (21): active(), bad(), chan(), check(), DISPLAY, dock_icon(), dock_win(), geom_h() (+13 more)

### Community 99 - "Security Audit Ops"
Cohesion: 0.16
Nodes (18): xenus_mirage_kind_t, sg_toggle_mirage(), audit_with_meta(), find_entry(), is_escape_op(), is_modify_op(), name_ok(), proc_comm() (+10 more)

### Community 100 - "Rlib Mock Support"
Cohesion: 0.12
Nodes (14): alloc_display(), big_requests_enable_reply(), ensure_x11_socket_dir(), MockHandle, NEXT_DISPLAY, NEXT_PATH, push_u16(), push_u32() (+6 more)

### Community 101 - "Desktop Wallpaper"
Cohesion: 0.20
Nodes (19): cstr(), MODE_CENTER, MODE_FILL, MODE_FIT, mode_index(), mode_name(), MODE_STRETCH, resolve() (+11 more)

### Community 102 - "UI Text Drawing"
Cohesion: 0.13
Nodes (11): draw_text(), draw_text_bold(), draw_text_clip(), draw_text_small(), focus_drop(), focus_track(), selfdrag_window(), ui_draw_traffic() (+3 more)

### Community 103 - "HAL Audio API"
Cohesion: 0.23
Nodes (17): ensure_ready(), hal_audio_available(), hal_audio_capabilities(), hal_audio_device_count(), hal_audio_get_device(), hal_audio_get_master_volume(), hal_audio_get_muted(), hal_audio_set_master_volume() (+9 more)

### Community 104 - "HAL Backend Selection"
Cohesion: 0.11
Nodes (12): hal_audio_module_init(), hal_audio_null_backend(), hal_is_android(), hal_backend_audio_android(), hal_backend_gpu_android(), hal_backend_bluetooth_linux(), hal_backend_audio(), hal_backend_bluetooth() (+4 more)

### Community 105 - "API Version & Logging"
Cohesion: 0.16
Nodes (16): xenus_log_level_t, xenus_log_sink_t, xenus_status_t, xenus_api_version_check(), xenus_api_version_string(), xenus_log(), xenus_log_level_name(), xenus_log_set_sink() (+8 more)

### Community 106 - "Desktop X Property Helpers"
Cohesion: 0.12
Nodes (20): ANY_PROPERTY_TYPE, Atom, BUTTON_PRESS_MASK, change_property32(), change_property8(), EXPOSURE_MASK, KEY_PRESS_MASK, PROPERTY_CHANGE_MASK (+12 more)

### Community 107 - "Rlib Screen Info ABI"
Cohesion: 0.10
Nodes (20): xr_screen_info, bitmap_bit_order, black_pixel, colormap, height, height_mm, image_byte_order, max_keycode (+12 more)

### Community 108 - "Graphics Image Math"
Cohesion: 0.12
Nodes (18): round_up_bits(), scanline_pad(), xy_image_len(), z_image_len(), GraphicsError, EmptyList, ExtensionUnavailable, ImageDepthMismatch (+10 more)

### Community 109 - "UCore Wallpaper"
Cohesion: 0.20
Nodes (15): be16(), be32(), le16(), le32(), MODE_CENTER, MODE_FILL, MODE_FIT, MODE_STRETCH (+7 more)

### Community 110 - "Android Audio Backend"
Cohesion: 0.19
Nodes (11): android_audio_count(), android_audio_get(), android_audio_get_muted(), android_audio_get_volume(), android_audio_probe(), android_audio_set_muted(), android_audio_set_volume(), pulse_alive() (+3 more)

### Community 111 - "BIOS Detection"
Cohesion: 0.30
Nodes (16): copy_str(), detect_audio(), detect_network(), detect_termux(), detect_x11(), detect_xenus(), exec_exists(), file_exists() (+8 more)

### Community 112 - "Tray Widget"
Cohesion: 0.19
Nodes (12): tray_button(), tray_dock(), tray_expose(), tray_find(), tray_handle_event(), tray_icon_at(), tray_layout(), tray_move_icons() (+4 more)

### Community 113 - "Rlib Connection Mock Tests"
Cohesion: 0.29
Nodes (15): connects_via_linux_abstract_socket(), focus_request(), handles_partial_server_writes_and_preserves_out_of_order_replies(), negotiates_big_requests_and_enforces_negotiated_dmax(), options(), preserves_events_and_errors_while_waiting_for_reply(), queue_overflow_preserves_deferred_packet_and_recovers(), rejects_setup_failure_and_authentication_required() (+7 more)

### Community 114 - "Rlib Test Extensions"
Cohesion: 0.18
Nodes (11): AuthSource, Default, File, None, ConnectionOptions, supported(), disconnect_surfaces_errors_without_panicking_or_wedging(), finish_setup() (+3 more)

### Community 115 - "API Config Table"
Cohesion: 0.24
Nodes (17): clear_table(), default_path(), find_value(), post_config_changed(), trim(), xenus_config_clear(), xenus_config_count(), xenus_config_get() (+9 more)

### Community 116 - "Settings Config Schema"
Cohesion: 0.29
Nodes (17): xenus_cfg_set_bool(), apply_cfg(), define_schema(), ensure_ready(), palette_field(), reload_for_write(), save_and_apply(), settings_prefs_init() (+9 more)

### Community 117 - "Rlib Integration Test"
Cohesion: 0.15
Nodes (15): xenus_window, xenus_window_attrs, background, height, override_redirect, xenus_window_attrs_t, title, width (+7 more)

### Community 118 - "Rlib Window Config ABI"
Cohesion: 0.12
Nodes (17): xr_window_config, background_pixel, border_width, class_hint, depth, event_mask, has_background, has_event_mask (+9 more)

### Community 119 - "Rlib Graphics Tests"
Cohesion: 0.38
Nodes (15): connect(), get_image_reply(), graphics_lifecycle_and_typed_client_operations(), graphics_server_errors_sequence_errors_and_malformed_replies_surface(), i16le(), image_and_argument_validation_rejects_before_transmission(), next_request(), options() (+7 more)

### Community 120 - "Security Audit Log"
Cohesion: 0.19
Nodes (12): event_ok(), xenus_audit_count(), xenus_audit_event_name(), xenus_audit_get(), xenus_audit_log(), xenus_audit_total(), ensure_defaults(), xenus_policy_get() (+4 more)

### Community 121 - "Cache Benchmarks"
Cohesion: 0.23
Nodes (11): bench_bytes(), bench_enforce(), bench_enforce_median(), bench_register_hit(), bench_register_miss(), bench_set(), bench_trim(), main() (+3 more)

### Community 122 - "Recovery Tool"
Cohesion: 0.23
Nodes (14): time, audit(), bypass(), enroll(), generate_key(), main(), path(), read_hash() (+6 more)

### Community 123 - "HAL Test Utilities"
Cohesion: 0.21
Nodes (6): hal_status_str(), hal_version(), gpu_type_str(), main(), print_module(), test_status_strings()

### Community 124 - "HAL GPU API"
Cohesion: 0.24
Nodes (11): ensure_ready(), hal_gpu_available(), hal_gpu_capabilities(), hal_gpu_count(), hal_gpu_get_info(), hal_gpu_module_init(), hal_gpu_null_backend(), hal_gpu_primary() (+3 more)

### Community 125 - "BIOS Config Diff"
Cohesion: 0.14
Nodes (15): xenus_bios_android_t, xenus_bios_boot_t, xenus_bios_diff_t, xenus_bios_drivers_t, xenus_bios_issue_t, xenus_bios_recovery_t, xenus_bios_system_t, xenus_bios_ucore_t (+7 more)

### Community 126 - "DNS Test Bench"
Cohesion: 0.28
Nodes (15): bench_parse(), compare_buffers(), main(), put_name(), read_u16(), ref_build_query(), ref_parse_response(), ref_skip_name() (+7 more)

### Community 127 - "HAL Init Dispatch"
Cohesion: 0.22
Nodes (10): hal_audio_backend_name(), hal_bluetooth_backend_name(), hal_gpu_backend_name(), hal_check_init(), hal_init(), hal_is_inited(), hal_module_available(), hal_module_enabled() (+2 more)

### Community 128 - "Rlib Reply Decoder Tests"
Cohesion: 0.35
Nodes (11): all_stage5_reply_decoders_reject_every_truncation(), color_replies_decode_and_validate_lengths(), get_image_reply_decodes_depth_visual_and_payload(), i16le(), query_colors_reply_decodes_exact_length_and_overflow_cases(), query_font_reply_decodes_and_validates_structure(), reply(), sample_font_reply() (+3 more)

### Community 129 - "Rlib Font Info ABI"
Cohesion: 0.14
Nodes (14): xr_font_info, all_chars_exist, ascent, default_char, descent, draw_direction, max_ascent, max_byte1 (+6 more)

### Community 130 - "Rlib Event Queue Tests"
Cohesion: 0.28
Nodes (9): base_event(), coalesces_adjacent_motion_and_expose_only(), expose(), expose_coalescing_preserves_send_event_boundary(), expose_coalescing_skips_unrepresentable_boundary_union(), motion(), motion_coalescing_preserves_child_hint_and_send_event_differences(), queue_bounds_bytes_and_events_without_dropping() (+1 more)

### Community 131 - "Rlib Event Decoding Tests"
Cohesion: 0.44
Nodes (12): focus_keymap_and_expose_events_decode(), generic_event_validates_total_length_and_borrows_extra_data(), graphics_noexpose_visibility_and_structural_events_decode(), i16le(), key_press_decodes_wire_fields_and_send_event_bit(), key_release_button_motion_and_crossing_events_decode(), malformed_events_are_rejected(), p() (+4 more)

### Community 132 - "Android Bluetooth Backend"
Cohesion: 0.33
Nodes (8): android_bt_adapter_count(), android_bt_adapter_get(), android_bt_get_powered(), android_bt_probe(), android_bt_set_discovery(), android_bt_set_powered(), hal_backend_bluetooth_android(), lin()

### Community 133 - "Xenus Event Struct"
Cohesion: 0.17
Nodes (12): xenus_event, code, height, id, state, text, time_ms, type (+4 more)

### Community 134 - "Connection Setup IO"
Cohesion: 0.21
Nodes (9): connect_unix_stream(), Setup, MAX_QUEUED_PACKET_BYTES, MAX_QUEUED_PACKETS, MAX_SERVER_PACKET_BYTES, MAX_SETUP_RESPONSE_BYTES, packet_length_with_extra(), read_setup_packet() (+1 more)

### Community 135 - "Rlib Benchmarks"
Cohesion: 0.55
Nodes (9): draw_batch(), elapsed_us(), event_batch(), main(), now_ns(), open_close(), property_batch(), sync_roundtrip() (+1 more)

### Community 136 - "HAL Test Fixtures"
Cohesion: 0.38
Nodes (10): build_android_tree(), build_fake_tree(), main(), make_dirs(), pulse_listen(), rm_rf(), test_missing_root(), test_subset_init() (+2 more)

### Community 137 - "Rlib Auth Tests"
Cohesion: 0.29
Nodes (7): be16(), NEXT, parses_xauthority_and_redacts_cookie_in_debug(), push_record(), rejects_oversized_or_missing_xauthority_files(), rejects_truncated_xauthority_records(), temp_path()

### Community 138 - "Security Capability Checks"
Cohesion: 0.24
Nodes (4): deny(), find_subject(), xenus_security_check(), xenus_security_has()

### Community 139 - "Rlib Status Codes"
Cohesion: 0.18
Nodes (11): xr_status, XR_ERR_ARG, XR_ERR_BUFFER, XR_ERR_CONNECTION, XR_ERR_DISPLAY, XR_ERR_INTERNAL, XR_ERR_PROTOCOL, XR_ERR_QUEUE (+3 more)

### Community 140 - "Protocol Notify Detail"
Cohesion: 0.18
Nodes (10): NotifyDetail, Ancestor, Inferior, None, Nonlinear, NonlinearVirtual, Pointer, PointerRoot (+2 more)

### Community 141 - "Extension Registry"
Cohesion: 0.31
Nodes (6): ExtensionRegistry, XkbSupport, Supported, Unsupported, XkbVersion, QueryExtensionReply

### Community 142 - "Install Test Script"
Cohesion: 0.40
Nodes (8): bad(), do_install(), do_repair(), do_uninstall(), do_verify(), ok(), same_file(), install_test.sh script

### Community 143 - "Protocol Packet Types"
Cohesion: 0.25
Nodes (5): PacketKind, Error, Event, Reply, Request

### Community 144 - "Protocol Configure Events"
Cohesion: 0.22
Nodes (8): ConfigureRequestEvent, StackMode, Above, Below, BottomIf, Opposite, TopIf, Unknown

### Community 145 - "Bugfix Verify Script"
Cohesion: 0.33
Nodes (7): bad(), DISPLAY, HOME, ok(), pix(), bugfix_verify.sh script, shot()

### Community 146 - "Rlib Stage3 Example"
Cohesion: 0.32
Nodes (3): main(), proc_cpu_ticks(), proc_status_kb()

### Community 147 - "Plugin Info ABI"
Cohesion: 0.25
Nodes (8): xenus_plugin_info, abi_version, api_major, api_minor, description, info_size, name, version

### Community 149 - "Rlib Arc ABI"
Cohesion: 0.29
Nodes (7): xr_arc, angle1, angle2, height, width, x, y

### Community 150 - "Protocol Circulate Events"
Cohesion: 0.29
Nodes (6): CirculateNotifyEvent, CirculatePlace, Bottom, Top, Unknown, CirculateRequestEvent

### Community 151 - "Protocol Colormap Events"
Cohesion: 0.29
Nodes (5): ColormapNotifyEvent, ColormapState, Installed, Uninstalled, Unknown

### Community 152 - "Protocol Mapping Events"
Cohesion: 0.29
Nodes (6): MappingNotifyEvent, MappingRequest, Keyboard, Modifier, Pointer, Unknown

### Community 153 - "Protocol Property Events"
Cohesion: 0.29
Nodes (5): PropertyNotifyEvent, PropertyState, Deleted, NewValue, Unknown

### Community 154 - "BIOS UI Test Script"
Cohesion: 0.52
Nodes (5): bad(), HOME, log(), ok(), bios_ui_test.sh script

### Community 155 - "Rlib Shape Extents ABI"
Cohesion: 0.33
Nodes (6): xr_rectangle_t, xr_shape_extents, bounding, bounding_shaped, clip, clip_shaped

### Community 156 - "Rlib Server Error ABI"
Cohesion: 0.33
Nodes (6): xr_server_error, error_code, major_opcode, minor_opcode, resource_id, sequence

### Community 157 - "Screenshot Script"
Cohesion: 0.40
Nodes (4): DISPLAY, HOME, shoot2.sh script, shot()

### Community 158 - "Config Header Types"
Cohesion: 0.40
Nodes (3): xenus_cfg_source_t, xenus_cfg_type_t, xenus_cfg_type_name()

### Community 159 - "Rlib Extension Info ABI"
Cohesion: 0.40
Nodes (5): xr_extension_info, first_error, first_event, major_opcode, present

### Community 160 - "Rlib Rectangle ABI"
Cohesion: 0.40
Nodes (5): xr_rectangle, height, width, x, y

### Community 161 - "Rlib Segment ABI"
Cohesion: 0.40
Nodes (5): xr_segment, x1, x2, y1, y2

### Community 162 - "Rlib XKB Info ABI"
Cohesion: 0.40
Nodes (5): xr_xkb_info, extension_present, major, minor, supported

### Community 163 - "Protocol Client Message"
Cohesion: 0.40
Nodes (5): ClientMessageData, Bytes, Longs, Shorts, ClientMessageEvent

### Community 164 - "Protocol Backing Store"
Cohesion: 0.40
Nodes (5): BackingStore, Always, NotUseful, Unknown, WhenMapped

### Community 165 - "Protocol Window Class"
Cohesion: 0.40
Nodes (5): WindowClass, CopyFromParent, InputOnly, InputOutput, Unknown

### Community 166 - "Screenshot Helper"
Cohesion: 0.40
Nodes (3): DISPLAY, HOME, shoot.sh script

### Community 167 - "Desktop Config Value Types"
Cohesion: 0.50
Nodes (4): Kind, Boolean, Integer, Text

### Community 168 - "Rlib Drawable ABI"
Cohesion: 0.50
Nodes (4): xr_drawable, handle, kind, reserved

### Community 169 - "Rlib GC Config ABI"
Cohesion: 0.50
Nodes (4): xr_gc_config, mask, value_count, values

### Community 170 - "Rlib RGB ABI"
Cohesion: 0.50
Nodes (4): xr_rgb, blue, green, red

## Knowledge Gaps
- **430 isolated node(s):** `name`, `version`, `description`, `author`, `version_major` (+425 more)
  These have ≤1 connection - possible missing edges. (Counts symbols only; 1137 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **12 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Client` connect `Rlib Client Core` to `Rlib C API Types`, `Rlib Graphics Protocol Tests`, `Protocol Reply Decoding`, `Rlib Grab Tests`, `Focus & Keyboard Input`, `Event Queue`, `Rlib Grab Replies`, `Rlib Graphics Client`, `Extension Registry`, `Rlib Window Specs`, `Rlib Stage3 Example`, `Rlib Test Extensions`, `Rlib Connection Layer`, `Rlib Graphics Tests`, `Rlib Server Errors`, `Input State & Grab`, `Rlib Resource Manager`?**
  _High betweenness centrality (0.022) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `Client` (e.g. with `ShapeState` and `ExtensionRegistry`) actually correct?**
  _`Client` has 2 INFERRED edges - model-reasoned connections that need verification._
- **What connects `name`, `version`, `description` to the rest of the system?**
  _430 weakly-connected nodes found - possible missing edges._
- **Should `Rlib C API Types` be split into smaller, more focused modules?**
  _Cohesion score 0.05279103234113459 - nodes in this community are weakly interconnected._
- **Why does `PATH` connect `Xauthority Auth` to `Installer Manifest`, `Rlib Mock Support`, `Desktop Wallpaper`, `Core Process Info`, `Syscalls & Utilities`, `Hardware Probe`, `Core Runner & Process`, `App Discovery & Launcher`, `Desktop Util Helpers`, `Desktop File Operations`, `Desktop Session Autostart`?**
  _High betweenness centrality (0.022) - this node is a cross-community bridge._
- **Should `X11 Protocol Encoding` be split into smaller, more focused modules?**
  _Cohesion score 0.05194375516956162 - nodes in this community are weakly interconnected._
- **Why does `ClientError` connect `Rlib Client Core` to `Rlib C API Types`, `X11 Protocol Encoding`, `Protocol Reply Decoding`, `Focus & Keyboard Input`, `Rlib Grab Replies`, `Event Queue`, `Graphics Image Math`, `Rlib Graphics Client`, `Rlib Connection Layer`, `Display Connection`, `Rlib Resource Manager`?**
  _High betweenness centrality (0.016) - this node is a cross-community bridge._