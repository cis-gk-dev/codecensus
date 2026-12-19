import 'package:flutter/services.dart';

/// Native side: `macos/Runner/PanelState.swift`.
const _channel = MethodChannel('jp.codecensus.codecensusDesktop/panel_state');

/// Asks the macOS runner to remove the folder the system panel remembered in
/// the app's preferences. Other platforms have no such channel and do nothing.
Future<void> forgetPanelFolder() async {
  try {
    await _channel.invokeMethod<void>('clear');
  } on MissingPluginException {
    // Not macOS, or a test host.
  }
}

/// Wraps a folder picker so the panel's remembered folder is removed after
/// every use, whether the user picked a folder, cancelled or the panel failed.
Future<String?> Function() forgettingPanel(
  Future<String?> Function() pick, {
  Future<void> Function() forget = forgetPanelFolder,
}) => () async {
  try {
    return await pick();
  } finally {
    await forget();
  }
};
