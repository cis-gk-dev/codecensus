//! Device capabilities an app declares: `Info.plist` usage keys and background
//! modes, entitlements, Xcode `INFOPLIST_KEY_` settings and Android
//! permissions. Packages that use a device are rows in `vendors`.

use std::collections::BTreeSet;

use crate::extract::FileInput;
use crate::report::DeviceCapability as V;

use super::names::Hit;
use super::Seen;

/// `Info.plist` usage keys by their start, and whole entitlement keys and
/// background modes.
const APPLE_KEYS: &[(&str, V)] = &[
    ("NSBluetooth", V::Bluetooth),
    ("NSAccessorySetup", V::Bluetooth),
    ("bluetooth-central", V::Bluetooth),
    ("bluetooth-peripheral", V::Bluetooth),
    ("com.apple.security.device.bluetooth", V::Bluetooth),
    ("NSCameraUsageDescription", V::Camera),
    ("com.apple.security.device.camera", V::Camera),
    ("NSMicrophoneUsageDescription", V::Microphone),
    ("com.apple.security.device.audio-input", V::Microphone),
    ("NSLocation", V::Location),
    (
        "com.apple.security.personal-information.location",
        V::Location,
    ),
    ("NSHealth", V::Health),
    ("com.apple.developer.healthkit", V::Health),
    ("aps-environment", V::Notifications),
    ("com.apple.developer.aps-environment", V::Notifications),
    ("remote-notification", V::Notifications),
    ("NSContactsUsageDescription", V::Contacts),
    (
        "com.apple.security.personal-information.addressbook",
        V::Contacts,
    ),
    ("NSCalendars", V::Calendar),
    (
        "com.apple.security.personal-information.calendars",
        V::Calendar,
    ),
    ("NSPhotoLibrary", V::PhotoLibrary),
    ("NSMotionUsageDescription", V::Motion),
    ("NFCReaderUsageDescription", V::Nfc),
    ("com.apple.developer.nfc", V::Nfc),
    ("NSFaceIDUsageDescription", V::Biometrics),
    ("NSScreenCaptureUsageDescription", V::ScreenCapture),
];

/// Android permission names, after `android.permission.` or
/// `android.permission.health.`.
const ANDROID_PERMISSIONS: &[(&str, V)] = &[
    ("BLUETOOTH", V::Bluetooth),
    ("CAMERA", V::Camera),
    ("RECORD_AUDIO", V::Microphone),
    ("CAPTURE_AUDIO_OUTPUT", V::Microphone),
    ("FOREGROUND_SERVICE_MICROPHONE", V::Microphone),
    ("ACCESS_FINE_LOCATION", V::Location),
    ("ACCESS_COARSE_LOCATION", V::Location),
    ("ACCESS_BACKGROUND_LOCATION", V::Location),
    ("FOREGROUND_SERVICE_LOCATION", V::Location),
    ("BODY_SENSORS", V::Health),
    ("health.", V::Health),
    ("POST_NOTIFICATIONS", V::Notifications),
    ("CALL_PHONE", V::PhoneCalls),
    ("ANSWER_PHONE_CALLS", V::PhoneCalls),
    ("READ_CALL_LOG", V::PhoneCalls),
    ("WRITE_CALL_LOG", V::PhoneCalls),
    ("CALL_PRIVILEGED", V::PhoneCalls),
    ("READ_CONTACTS", V::Contacts),
    ("WRITE_CONTACTS", V::Contacts),
    ("READ_CALENDAR", V::Calendar),
    ("WRITE_CALENDAR", V::Calendar),
    ("READ_MEDIA_IMAGES", V::PhotoLibrary),
    ("ACTIVITY_RECOGNITION", V::Motion),
    ("NFC", V::Nfc),
    ("USE_BIOMETRIC", V::Biometrics),
    ("USE_FINGERPRINT", V::Biometrics),
    ("FOREGROUND_SERVICE_MEDIA_PROJECTION", V::ScreenCapture),
    ("CAPTURE_VIDEO_OUTPUT", V::ScreenCapture),
];

pub(super) fn wants(file: &FileInput) -> bool {
    file.has_extension("plist")
        || file.has_extension("entitlements")
        || file.has_extension("pbxproj")
        || file.has_name("AndroidManifest.xml")
}

fn apple(key: &str) -> Option<V> {
    APPLE_KEYS
        .iter()
        .find(|(row, _)| key.starts_with(row))
        .map(|(_, kind)| *kind)
}

/// One piece of evidence per distinct key or permission of a file.
pub(super) fn read(file: &FileInput, text: &str, seen: &mut Seen) {
    let android = file.has_name("AndroidManifest.xml");
    let project = file.has_extension("pbxproj");
    let mut keys: BTreeSet<&str> = BTreeSet::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.len() > 2000 {
            continue;
        }
        let (key, kind) = if android {
            let Some(at) = line.find("android.permission.") else {
                continue;
            };
            if line.contains("tools:node=\"remove\"") || line.contains("android:permission=") {
                continue;
            }
            let name = &line[at + "android.permission.".len()..];
            let name = name.split('"').next().unwrap_or("");
            let kind = ANDROID_PERMISSIONS
                .iter()
                .find(|(row, _)| {
                    name == *row
                        || (row.ends_with('.') && name.starts_with(row))
                        || (*row == "BLUETOOTH" && name.starts_with("BLUETOOTH_"))
                })
                .map(|(_, kind)| *kind);
            (name, kind)
        } else if project {
            let Some(rest) = line.strip_prefix("INFOPLIST_KEY_") else {
                continue;
            };
            let key = rest.split([' ', '=']).next().unwrap_or("");
            (key, apple(key))
        } else {
            let inner = ["key", "string"]
                .iter()
                .find_map(|tag| line.strip_prefix(&format!("<{tag}>"))?.split('<').next());
            let Some(key) = inner else {
                continue;
            };
            (key, apple(key))
        };
        if let Some(kind) = kind {
            if keys.insert(key) {
                seen.line = index as u64 + 1;
                seen.use_of(Hit::Device(kind));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::read;
    use crate::extract::FileInput;
    use crate::extractors::touchpoints::names::Hit;
    use crate::extractors::touchpoints::Seen;
    use crate::report::DeviceCapability as V;

    fn found(path: &str, text: &str) -> Vec<(V, u64)> {
        let mut seen = Seen::default();
        read(&FileInput::for_test(path, text), text, &mut seen);
        seen.evidence()
            .into_iter()
            .filter_map(|(hit, n)| match hit {
                Hit::Device(kind) => Some((kind, n)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn plist_keys_modes_and_android_permissions_are_counted_once_each() {
        assert_eq!(
            found(
                "ios/Runner/Info.plist",
                "<dict>\n<key>NSBluetoothAlwaysUsageDescription</key>\n<string>x</string>\n\
                 <key>UIBackgroundModes</key>\n<array>\n<string>bluetooth-central</string>\n</array>\n\
                 <key>NSCameraUsageDescription</key>\n<string>y</string>\n</dict>\n",
            ),
            vec![(V::Bluetooth, 2), (V::Camera, 1)]
        );
        assert_eq!(
            found(
                "app/src/main/AndroidManifest.xml",
                "<uses-permission android:name=\"android.permission.BLUETOOTH_CONNECT\"/>\n\
                 <uses-permission android:name=\"android.permission.RECORD_AUDIO\"/>\n\
                 <uses-permission android:name=\"android.permission.RECORD_AUDIO\"/>\n\
                 <uses-permission android:name=\"android.permission.INTERNET\"/>\n",
            ),
            vec![(V::Bluetooth, 1), (V::Microphone, 1)]
        );
    }

    #[test]
    fn a_description_a_removed_permission_and_another_key_are_not_devices() {
        assert!(found(
            "Info.plist",
            "<key>CFBundleName</key>\n<string>Camera and Bluetooth</string>\n",
        )
        .is_empty());
        assert!(found(
            "AndroidManifest.xml",
            "<uses-permission android:name=\"android.permission.CAMERA\" tools:node=\"remove\"/>\n\
             <uses-permission android:name=\"android.permission.VIBRATE\"/>\n",
        )
        .is_empty());
    }
}
