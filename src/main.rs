mod service;

use clap::{Parser, Subcommand};
use core_foundation::base::TCFType;
use core_foundation::runloop::{CFRunLoop, CFRunLoopStop, kCFRunLoopCommonModes};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventType, CGKeyCode, CallbackResult, EventField, KeyCode,
};
use serde::Deserialize;
use serde::de::{self, Deserializer};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Parser)]
#[command(name = "keycast", about = "Keyboard remapper for macOS")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Set up app bundle and launchd plist
    Setup,
    /// Start the service (runs setup on first run, updates binary otherwise)
    Start,
    /// Stop the service
    Stop,
    /// Check if service is running
    Status,
    /// Show service logs (stdout + stderr)
    Logs {
        /// Follow log output
        #[arg(short, long)]
        follow: bool,
        /// Number of lines to show
        #[arg(short = 'n', long = "lines", default_value = "50")]
        lines: u32,
    },
}

// IOKit bindings for caps lock toggle
mod iokit {
    use std::ffi::c_void;

    const K_IO_HIDCAPS_LOCK_STATE: u32 = 1;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        pub fn IOHIDSetModifierLockState(handle: *mut c_void, selector: u32, state: bool) -> i32;
    }

    pub fn set_caps_lock(state: bool) {
        unsafe {
            IOHIDSetModifierLockState(std::ptr::null_mut(), K_IO_HIDCAPS_LOCK_STATE, state);
        }
    }
}

fn key_name_to_code(name: &str) -> Option<CGKeyCode> {
    Some(match name.to_lowercase().as_str() {
        "a" => KeyCode::ANSI_A,
        "b" => KeyCode::ANSI_B,
        "c" => KeyCode::ANSI_C,
        "d" => KeyCode::ANSI_D,
        "e" => KeyCode::ANSI_E,
        "f" => KeyCode::ANSI_F,
        "g" => KeyCode::ANSI_G,
        "h" => KeyCode::ANSI_H,
        "i" => KeyCode::ANSI_I,
        "j" => KeyCode::ANSI_J,
        "k" => KeyCode::ANSI_K,
        "l" => KeyCode::ANSI_L,
        "m" => KeyCode::ANSI_M,
        "n" => KeyCode::ANSI_N,
        "o" => KeyCode::ANSI_O,
        "p" => KeyCode::ANSI_P,
        "q" => KeyCode::ANSI_Q,
        "r" => KeyCode::ANSI_R,
        "s" => KeyCode::ANSI_S,
        "t" => KeyCode::ANSI_T,
        "u" => KeyCode::ANSI_U,
        "v" => KeyCode::ANSI_V,
        "w" => KeyCode::ANSI_W,
        "x" => KeyCode::ANSI_X,
        "y" => KeyCode::ANSI_Y,
        "z" => KeyCode::ANSI_Z,
        "1" => KeyCode::ANSI_1,
        "2" => KeyCode::ANSI_2,
        "3" => KeyCode::ANSI_3,
        "4" => KeyCode::ANSI_4,
        "5" => KeyCode::ANSI_5,
        "6" => KeyCode::ANSI_6,
        "7" => KeyCode::ANSI_7,
        "8" => KeyCode::ANSI_8,
        "9" => KeyCode::ANSI_9,
        "0" => KeyCode::ANSI_0,
        "return" | "enter" => KeyCode::RETURN,
        "escape" | "esc" => KeyCode::ESCAPE,
        "backspace" => KeyCode::DELETE,
        "delete" => KeyCode::FORWARD_DELETE,
        "tab" => KeyCode::TAB,
        "space" => KeyCode::SPACE,
        "minus" | "-" => KeyCode::ANSI_MINUS,
        "equal" | "=" => KeyCode::ANSI_EQUAL,
        "[" | "left_bracket" | "open_bracket" => KeyCode::ANSI_LEFT_BRACKET,
        "]" | "right_bracket" | "close_bracket" => KeyCode::ANSI_RIGHT_BRACKET,
        "backslash" | "\\" => KeyCode::ANSI_BACKSLASH,
        "semicolon" | ";" => KeyCode::ANSI_SEMICOLON,
        "quote" | "'" => KeyCode::ANSI_QUOTE,
        "grave" | "`" | "grave_accent_and_tilde" => KeyCode::ANSI_GRAVE,
        "comma" | "," => KeyCode::ANSI_COMMA,
        "period" | "." => KeyCode::ANSI_PERIOD,
        "slash" | "/" => KeyCode::ANSI_SLASH,
        "caps_lock" | "capslock" | "caps" => KeyCode::CAPS_LOCK,
        "f1" => KeyCode::F1,
        "f2" => KeyCode::F2,
        "f3" => KeyCode::F3,
        "f4" => KeyCode::F4,
        "f5" => KeyCode::F5,
        "f6" => KeyCode::F6,
        "f7" => KeyCode::F7,
        "f8" => KeyCode::F8,
        "f9" => KeyCode::F9,
        "f10" => KeyCode::F10,
        "f11" => KeyCode::F11,
        "f12" => KeyCode::F12,
        "f13" => KeyCode::F13,
        "f14" => KeyCode::F14,
        "f15" => KeyCode::F15,
        "f16" => KeyCode::F16,
        "f17" => KeyCode::F17,
        "f18" => KeyCode::F18,
        "f19" => KeyCode::F19,
        "f20" => KeyCode::F20,
        "home" => KeyCode::HOME,
        "end" => KeyCode::END,
        "page_up" | "pageup" => KeyCode::PAGE_UP,
        "page_down" | "pagedown" => KeyCode::PAGE_DOWN,
        "left" | "left_arrow" => KeyCode::LEFT_ARROW,
        "right" | "right_arrow" => KeyCode::RIGHT_ARROW,
        "up" | "up_arrow" => KeyCode::UP_ARROW,
        "down" | "down_arrow" => KeyCode::DOWN_ARROW,
        "non_us_backslash" => KeyCode::ISO_SECTION,
        "volume_up" => KeyCode::VOLUME_UP,
        "volume_down" => KeyCode::VOLUME_DOWN,
        "mute" => KeyCode::MUTE,
        _ => return None,
    })
}

trait Modifier {
    fn hyper() -> Self;
}

impl Modifier for CGEventFlags {
    fn hyper() -> Self {
        CGEventFlags::CGEventFlagShift
            | CGEventFlags::CGEventFlagControl
            | CGEventFlags::CGEventFlagAlternate
            | CGEventFlags::CGEventFlagCommand
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct KeyCombo {
    keycode: CGKeyCode,
    modifiers: CGEventFlags,
}

/// Sentinel value for "hyper" target - means this key becomes the hyper modifier
const HYPER_KEY: CGKeyCode = 0xFFFF;

const MODIFIER_FLAGS: CGEventFlags = CGEventFlags::from_bits_truncate(
    CGEventFlags::CGEventFlagShift.bits()
        | CGEventFlags::CGEventFlagControl.bits()
        | CGEventFlags::CGEventFlagAlternate.bits()
        | CGEventFlags::CGEventFlagCommand.bits(),
);

impl KeyCombo {
    fn is_hyper(&self) -> bool {
        self.keycode == HYPER_KEY
    }
}

impl<'de> Deserialize<'de> for KeyCombo {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;

        // Special case: "hyper" alone means "become the hyper modifier"
        if s.eq_ignore_ascii_case("hyper") {
            return Ok(KeyCombo {
                keycode: HYPER_KEY,
                modifiers: CGEventFlags::hyper(),
            });
        }

        let mut modifiers = CGEventFlags::CGEventFlagNull;
        let mut key: Option<CGKeyCode> = None;

        for part in s.split('+').map(str::trim) {
            let part_lower = part.to_lowercase();
            match part_lower.as_str() {
                "shift" => modifiers |= CGEventFlags::CGEventFlagShift,
                "ctrl" | "control" => modifiers |= CGEventFlags::CGEventFlagControl,
                "alt" | "opt" => modifiers |= CGEventFlags::CGEventFlagAlternate,
                "cmd" | "command" => modifiers |= CGEventFlags::CGEventFlagCommand,
                "hyper" => modifiers = CGEventFlags::hyper(),
                _ => match key_name_to_code(&part_lower) {
                    Some(code) => key = Some(code),
                    None => return Err(de::Error::custom(format!("unknown key: {}", part))),
                },
            }
        }

        Ok(KeyCombo {
            keycode: key.ok_or_else(|| de::Error::custom(format!("no key found in: {}", s)))?,
            modifiers,
        })
    }
}

#[derive(Debug, Deserialize)]
struct Remap {
    from: KeyCombo,
    to: KeyCombo,
}

#[derive(Debug, Deserialize)]
struct TomlConfig {
    remap: Vec<Remap>,
}

#[derive(Debug, Default)]
struct Config {
    mappings: HashMap<KeyCombo, KeyCombo>,
    hyper_key: Option<CGKeyCode>,
}

impl Config {
    fn from_toml(toml_config: TomlConfig) -> Self {
        let mut mappings = HashMap::new();
        let mut hyper_key = None;

        for remap in toml_config.remap {
            let from = if remap.from.keycode == KeyCode::CAPS_LOCK && remap.to.is_hyper() {
                // Remap caps_lock (0x39) to F18 (0x6D) at hardware level
                // Hack to make caps lock usable as hyper key
                Command::new("hidutil").args([
                    "property",
                    "--set",
                    r#"{"UserKeyMapping":[{"HIDKeyboardModifierMappingSrc":0x700000039,"HIDKeyboardModifierMappingDst":0x70000006D}]}"#,
                ]).output().unwrap();

                // caps_lock -> hyper: use F18 (hidutil remaps physical caps_lock)
                KeyCombo {
                    keycode: KeyCode::F18,
                    modifiers: remap.from.modifiers,
                }
            } else {
                remap.from
            };

            if remap.to.is_hyper() {
                hyper_key = Some(from.keycode);
            }

            mappings.insert(from, remap.to);
        }

        Config {
            mappings,
            hyper_key,
        }
    }
}

fn config_path() -> PathBuf {
    service::home_dir().join(".config/keycast/config.toml")
}

fn load_config() -> Config {
    let config_path = config_path();
    let content = match fs::read_to_string(&config_path) {
        Ok(content) => content,
        Err(e) => {
            eprintln!(
                "Could not read config from {}: {}",
                config_path.display(),
                e
            );
            eprintln!("Create a config file at that path. Example:");
            eprintln!();
            eprintln!("  [[remap]]");
            eprintln!("  from = \"caps_lock\"");
            eprintln!("  to = \"hyper\"");
            eprintln!();
            eprintln!("  [[remap]]");
            eprintln!("  from = \"hyper+enter\"");
            eprintln!("  to = \"caps_lock\"");
            eprintln!();
            return Config::default();
        }
    };

    match toml::from_str::<TomlConfig>(&content) {
        Ok(toml_config) => Config::from_toml(toml_config),
        Err(e) => {
            eprintln!("Config parse error: {}", e);
            eprintln!("Using empty config");
            Config::default()
        }
    }
}

struct Remapper {
    config: Config,
    hyper_held: bool,
    caps_lock_on: bool,
    /// Tracks active remaps so KeyUp matches the KeyDown, even if modifiers
    /// were released early. Without this, a cmd+[ KeyDown remapped to alt+a
    /// followed by a bare [ KeyUp (cmd already released) sends a mismatched
    /// pair that confuses the app's key-state tracking.
    active_remaps: HashMap<CGKeyCode, KeyCombo>,
}

impl Remapper {
    fn new(config: Config) -> Self {
        Self {
            config,
            hyper_held: false,
            caps_lock_on: false,
            active_remaps: HashMap::new(),
        }
    }

    fn handle_event(&mut self, event: &CGEvent, event_type: CGEventType) -> CallbackResult {
        let keycode =
            event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as CGKeyCode;
        let flags = event.get_flags();

        let is_key_down = matches!(event_type, CGEventType::KeyDown);
        let is_key_up = matches!(event_type, CGEventType::KeyUp);

        // Handle hyper key - track held state and suppress the key
        if self.config.hyper_key == Some(keycode) {
            self.hyper_held = is_key_down;
            return CallbackResult::Drop;
        }

        // Build the current modifier state including hyper
        // Mask to only modifier bits - raw flags include non-modifier bits
        // (e.g. CGEventFlagNonCoalesced) that would break HashMap lookup
        let modifiers = if self.hyper_held {
            CGEventFlags::hyper()
        } else {
            flags & MODIFIER_FLAGS
        };

        // Look up mapping - try exact match first, then try with no modifiers (simple remap)
        let combo = KeyCombo { keycode, modifiers };
        let combo_no_mods = KeyCombo {
            keycode,
            modifiers: CGEventFlags::CGEventFlagNull,
        };

        // Check for exact modifier match first, then no-modifier match (simple remap)
        let mapping_result = if let Some(to) = self.config.mappings.get(&combo) {
            Some((to, false))
        } else {
            self.config
                .mappings
                .get(&combo_no_mods)
                .map(|to| (to, true))
        };

        if let Some((to, passthrough_modifiers)) = mapping_result {
            // Skip hyper target (already handled above)
            if to.is_hyper() {
                return CallbackResult::Drop;
            }

            // Special case: caps_lock needs IOKit to toggle
            if to.keycode == KeyCode::CAPS_LOCK {
                if is_key_down {
                    self.caps_lock_on = !self.caps_lock_on;
                    iokit::set_caps_lock(self.caps_lock_on);
                }
                return CallbackResult::Drop;
            }

            // Track the remap on KeyDown so the KeyUp can match;
            // clear on KeyUp to avoid stale entries.
            if !passthrough_modifiers {
                if is_key_down {
                    self.active_remaps.insert(keycode, to.clone());
                } else {
                    self.active_remaps.remove(&keycode);
                }
            }

            // Modify the event in place
            event.set_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE, to.keycode as i64);

            if !passthrough_modifiers {
                event.set_flags((flags & !MODIFIER_FLAGS) | to.modifiers);
            }
        } else if let Some(map) = self.active_remaps.remove(&keycode)
            && is_key_up
        {
            // KeyUp with no matching mapping — apply the remap from KeyDown
            // to keep the KeyDown/KeyUp pair consistent.
            event.set_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE, map.keycode as i64);
            event.set_flags((flags & !MODIFIER_FLAGS) | map.modifiers);
        } else if self.hyper_held {
            event.set_flags((flags & !MODIFIER_FLAGS) | CGEventFlags::hyper());
        }

        CallbackResult::Keep
    }
}

extern "C" fn handle_signal(_: i32) {
    unsafe {
        CFRunLoopStop(CFRunLoop::get_current().as_concrete_TypeRef());
    }
}

fn cleanup() {
    // Reset hidutil mapping
    Command::new("hidutil")
        .args(["property", "--set", r#"{"UserKeyMapping":[]}"#])
        .output()
        .unwrap();
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Setup) => return service::cmd_setup(),
        Some(Commands::Start) => return service::cmd_start(),
        Some(Commands::Stop) => return service::cmd_stop(),
        Some(Commands::Status) => return service::cmd_status(),
        Some(Commands::Logs { follow, lines }) => return service::cmd_logs(follow, lines),
        None => {}
    }
    // Set up signal handler for cleanup
    unsafe {
        libc::signal(libc::SIGINT, handle_signal as usize);
        libc::signal(libc::SIGTERM, handle_signal as usize);
    }

    let config = load_config();
    let remapper = std::sync::Arc::new(std::sync::Mutex::new(Remapper::new(config)));

    let remapper_clone = remapper.clone();
    let tap = CGEventTap::new(
        CGEventTapLocation::HID,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::FlagsChanged,
        ],
        move |_proxy, event_type, event| {
            let mut remapper = remapper_clone.lock().unwrap();
            remapper.handle_event(event, event_type)
        },
    );

    match tap {
        Ok(tap) => {
            let loop_source = tap.mach_port().create_runloop_source(0).unwrap();

            unsafe {
                CFRunLoop::get_current().add_source(&loop_source, kCFRunLoopCommonModes);
            }

            tap.enable();

            println!("Running... Press Ctrl+C to stop.");

            CFRunLoop::run_current();
        }
        Err(e) => {
            eprintln!("Error creating event tap: {:?}", e);
            eprintln!();
            eprintln!("This usually means the app doesn't have accessibility permissions.");
            eprintln!("Go to System Settings > Privacy & Security > Accessibility");
            eprintln!("and add this application.");
        }
    }

    cleanup();
}
