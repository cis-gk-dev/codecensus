import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:shop/main.dart' as app;

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('shop opens', (tester) async {
    app.main();
    await tester.pumpAndSettle();
    expect(find.text('Shop'), findsOneWidget);
  });
}
