import 'package:codecensus_desktop/panel_state.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('forgettingPanel', () {
    test('forgets after a pick and returns the picked path', () async {
      final calls = <String>[];
      final pick = forgettingPanel(() async {
        calls.add('pick');
        return '/a';
      }, forget: () async => calls.add('forget'));
      expect(await pick(), '/a');
      expect(calls, ['pick', 'forget']);
    });

    test('forgets after a cancel too', () async {
      final calls = <String>[];
      final pick = forgettingPanel(
        () async => null,
        forget: () async => calls.add('forget'),
      );
      expect(await pick(), isNull);
      expect(calls, ['forget']);
    });

    test(
      'forgets when the panel fails and still reports the failure',
      () async {
        final calls = <String>[];
        final pick = forgettingPanel(
          () async => throw StateError('panel'),
          forget: () async => calls.add('forget'),
        );
        await expectLater(pick(), throwsStateError);
        expect(calls, ['forget']);
      },
    );
  });

  test('forgetPanelFolder does nothing where the runner has no channel', () {
    expect(forgetPanelFolder(), completes);
  });
}
