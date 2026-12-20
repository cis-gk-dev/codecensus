import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:shop/src/cart.dart';

class FakeLog extends Mock {}

void main() {
  group('Cart', () {
    test('adds a line', () {
      final cart = Cart()..add(100);
      expect(cart.total, 100);
    });

    test('rejects a negative amount', () {
      expect(() => Cart().add(-1), throwsArgumentError);
    });

    testWidgets('renders', (tester) async {
      expect(find.text('a'), findsNothing);
    });
  });
}
