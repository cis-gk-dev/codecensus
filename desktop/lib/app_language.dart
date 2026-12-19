import 'dart:convert';
import 'dart:io';
import 'dart:ui' show Locale;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:path/path.dart' as p;

/// The languages the app is written in. Japanese is the default.
enum AppLanguage {
  ja(Locale('ja'), '日本語'),
  en(Locale('en'), 'English');

  const AppLanguage(this.locale, this.nativeName);

  final Locale locale;

  /// The language's name in that language, so it reads the same in both.
  final String nativeName;

  static AppLanguage fromCode(Object? code) => values.firstWhere(
    (language) => language.name == code,
    orElse: () => AppLanguage.ja,
  );
}

/// The language choice on disk: `language.json` holding `{"language":"en"}`,
/// in the app's support folder. It is the only setting the app saves, and the
/// file holds nothing else, so no folder path and no scan data can reach it.
class LanguageStore {
  const LanguageStore(this.file);

  /// `<application support folder>/language.json`.
  factory LanguageStore.inSupportFolder(Directory supportFolder) =>
      LanguageStore(File(p.join(supportFolder.path, fileName)));

  static const fileName = 'language.json';

  final File file;

  /// The saved language; Japanese when there is none or the file is unusable.
  Future<AppLanguage> load() async {
    try {
      final json = jsonDecode(await file.readAsString());
      return AppLanguage.fromCode(json is Map ? json['language'] : null);
    } on Object {
      return AppLanguage.ja;
    }
  }

  /// Best effort: a language that cannot be saved still applies until quit.
  Future<void> save(AppLanguage language) async {
    try {
      await file.parent.create(recursive: true);
      await file.writeAsString(jsonEncode({'language': language.name}));
    } on Object {
      // Nothing to tell the user: the switch itself worked.
    }
  }
}

/// The macOS runner's menu follows the app language through this channel
/// (`macos/Runner/MenuLanguage.swift`). Other platforms have no such channel
/// and do nothing.
const _menuChannel = MethodChannel(
  'jp.codecensus.codecensusDesktop/menu_language',
);

Future<void> setNativeMenuLanguage(AppLanguage language) async {
  try {
    await _menuChannel.invokeMethod<void>('set', language.name);
  } on MissingPluginException {
    // Not macOS, or a test host.
  }
}

/// The titles of the running app's menu bar items, for the integration test.
/// Null where there is no native menu channel.
Future<List<String>?> nativeMenuTitles() async {
  try {
    return await _menuChannel.invokeListMethod<String>('titles');
  } on MissingPluginException {
    return null;
  }
}

/// The language on screen. Changing it rebuilds the app's text only: the scan
/// state lives in the scan controller, which a language change never touches.
class LanguageController extends ValueNotifier<AppLanguage> {
  LanguageController({
    AppLanguage initial = AppLanguage.ja,
    this.store,
    this.onChanged = setNativeMenuLanguage,
  }) : super(initial);

  final LanguageStore? store;
  final Future<void> Function(AppLanguage language) onChanged;

  /// Tells the native menu the language the app started in.
  Future<void> applyNative() => onChanged(value);

  Future<void> select(AppLanguage language) async {
    if (language == value) return;
    value = language;
    await onChanged(language);
    await store?.save(language);
  }
}
